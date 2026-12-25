//! Run a command chosen on the authenticated device. The remote tool can
//! request a form, but cannot set its arguments or submit it.
use super::field;
use athleticstandard::cli::{self, Io, Parsed, Services, Terminal};
use athleticstandard::runtime::{
    keyring::{self, OsSecretStore, SecretStore},
    record_sync::{Run, Slot, Target},
    scheduler::Scheduler,
    ProcessEnvironment,
};
use athleticstandard::store::{OpenOptions, Store};
use athleticstandard::{Error, Result};
use athleticstandard_connect::{pace::RealWaiter, ProviderId};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Cursor, Read},
    path::Path,
    rc::Rc,
};

fn denied() -> Error {
    Error::refused("This operation needs a fresh review")
}

fn execute(input: &Value, argv: &[String], secrets: Rc<dyn SecretStore>) -> Result<Value> {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let supplied = Cursor::new(input["stdin"].as_str().unwrap_or_default().as_bytes());
    let mut stream: Box<dyn BufRead + '_> = if input["paste_back"] == true {
        Box::new(supplied.chain(std::io::stdin().lock().take(8192)))
    } else {
        Box::new(supplied)
    };
    let mut env = std::collections::BTreeMap::new();
    if let Some(token) = input["host_token"].as_str() {
        env.insert("ATH_HOST_TOKEN".into(), token.to_owned());
    }
    let io = Io {
        stdout: &mut out,
        stderr: &mut err,
        stdin: &mut stream,
        open_terminal: &mut || None,
        terminal: Terminal { stdin: true, ..Default::default() },
        cwd: Path::new(field(input, "path")?).parent().ok_or_else(denied)?.to_owned(),
        env,
    };
    let services = Services {
        secret_store: Some(secrets),
        prompt_secret: |_, reader| keyring::read_secret(reader),
        ..Default::default()
    };
    let status = cli::run(argv, io, services);
    Ok(json!({"status":status,"output":String::from_utf8_lossy(&out),"notes":String::from_utf8_lossy(&err)}))
}

fn provider(name: &str) -> Result<ProviderId> {
    ProviderId::from_name(name).ok_or_else(denied)
}

fn date(args: &cli::Args, flag: &str) -> Result<Option<chrono::NaiveDate>> {
    args.value(flag).map(|day| day.parse().map_err(|_| denied())).transpose()
}

pub fn jobs(name: &str, path: &Path) -> Result<Value> {
    let scheduler = Scheduler::for_this_computer(&ProcessEnvironment)?;
    Target {
        path,
        provider: provider(name)?,
        secrets: Rc::new(OsSecretStore::for_this_system()),
        scheduler: &scheduler,
    }
    .review_all_jobs()
}

fn reuse_slot(
    input: &Value,
    secrets: Rc<dyn SecretStore>,
    scheduler: &Scheduler,
    provider: ProviderId,
) -> Result<Slot> {
    let reuse = field(input, "reuse")?;
    if reuse == "computer" {
        return Ok(Slot::computer(secrets));
    }
    let path = Path::new(reuse);
    let store = Store::open(path, OpenOptions { read_only: true, ..Default::default() })?;
    Ok(Target { path, secrets, scheduler, provider }.checked(&store)?.1)
}

pub fn reuse_preview(input: &Value) -> Result<Value> {
    let id = provider(field(input, "provider")?)?;
    let scheduler = Scheduler::for_this_computer(&ProcessEnvironment)?;
    let slot = reuse_slot(input, Rc::new(OsSecretStore::for_this_system()), &scheduler, id)?;
    slot.account(id)
}

pub fn impact(input: &Value) -> Result<Value> {
    let path = Path::new(field(input, "path")?);
    let store = Store::open(path, OpenOptions { read_only: true, ..Default::default() })?;
    let scheduler = Scheduler::for_this_computer(&ProcessEnvironment)?;
    Target {
        path,
        provider: provider(field(input, "provider")?)?,
        scheduler: &scheduler,
        secrets: Rc::new(OsSecretStore::for_this_system()),
    }
    .impact(&store)
}

pub fn run(input: &Value) -> Result<Value> {
    let path = Path::new(field(input, "path")?);
    let argv: Vec<String> = serde_json::from_value(input["argv"].clone()).map_err(|_| denied())?;
    let secrets: Rc<dyn SecretStore> = Rc::new(OsSecretStore::for_this_system());
    let args = match cli::parse::parse(&argv) {
        Parsed::Done(_) => return execute(input, &argv, secrets),
        Parsed::Run(args) => args,
    };
    if format!("ath {}", args.path.join(" ")).trim_end() != field(input, "command")? {
        return Err(denied());
    }
    let command = args.path.as_slice();
    if command == ["import"] && input["review_only"] == true {
        // The CLI can save or clear a conflict list even with --json. A
        // cancelled review must leave any earlier resolutions untouched.
        let directory = path.parent().ok_or_else(denied)?;
        let package = directory.join(args.argument("path").ok_or_else(denied)?);
        let route = athleticstandard::import::classify(&package, args.value("mapping").is_some())?;
        if matches!(route, athleticstandard::import::ImportRoute::Package) {
            let store = Store::open(path, OpenOptions { read_only: true, ..Default::default() })?;
            let preview = athleticstandard::package::preview_package_import(&store, &package)?;
            return Ok(json!({"status":0, "output":json!(preview).to_string()}));
        }
    }
    if command == ["key", "set"]
        && args.argument("gateway") == Some("garmin")
        && (secrets.get(keyring::GARMIN_ACCOUNT).is_some()
            || !jobs("garmin", path)?.as_array().is_some_and(Vec::is_empty))
    {
        return Err(Error::refused("Review and revoke the existing Garmin login before replacing it"));
    }
    if !matches!(command, ["pull"] | ["connect", _] | ["disconnect"] | ["sync", _]) || command == ["connect", "list"] {
        return execute(input, &argv, secrets);
    }
    let mut store = Store::open(path, OpenOptions::default())?;
    let scheduler = Scheduler::for_this_computer(&ProcessEnvironment)?;
    let target = |provider| Target { provider, path, secrets: secrets.clone(), scheduler: &scheduler };
    let owner_file = input["owner_token_file"].as_str().map(Into::into);
    let selected = || provider(args.argument("provider").ok_or_else(denied)?);
    let mut results = Vec::new();
    match command {
        ["connect", "status"] | ["sync", "status"] => {
            for id in ProviderId::ALL {
                let t = target(id);
                if let Ok((binding, _)) = t.checked(&store) {
                    let installed = scheduler.checked_entries()?.contains(&t.entry());
                    results.push(json!({"provider":id.as_str(),"account":binding.account,"connection":binding.connection,
                        "scheduled":installed && binding.schedule_until.is_some_and(|t| t>chrono::Utc::now().timestamp()),
                        "expires":binding.schedule_until}));
                }
            }
        }
        ["connect", name] => {
            let t = target(provider(name)?);
            if scheduler.checked_entries()?.contains(&t.entry()) {
                return Err(denied());
            }
            let slot = if input["reuse"].is_string() {
                let slot = reuse_slot(input, secrets.clone(), &scheduler, t.provider)?;
                if slot.account(t.provider)? != input["account"] {
                    return Err(denied());
                }
                slot
            } else {
                let slot = Slot::new(secrets.clone());
                let answer = execute(input, &argv, Rc::new(slot.clone()))?;
                if answer["status"] != 0 {
                    return Ok(answer);
                }
                slot
            };
            let binding = t.link(&store, &slot, owner_file)?;
            results.push(json!({"connected":name,"account":binding.account,"scheduled":false}));
        }
        ["disconnect"] | ["sync", "off"] => {
            let t = target(selected()?);
            if input["impact"].is_object() && command == ["disconnect"] {
                let result = t.revoke_login(&store, &input["impact"], None)?;
                return Ok(json!({"status":0,"results":[result]}));
            }
            if input["jobs"].is_array() && command == ["sync", "off"] {
                t.stop_reviewed_jobs(&input["jobs"])?;
            } else {
                t.stop(&store, command == ["disconnect"])?;
            }
            results.push(json!({"stopped":t.provider.as_str(),"unlinked":command==["disconnect"]}));
        }
        ["sync", "on"] => {
            let t = target(selected()?);
            let until = input["until"].as_i64().ok_or_else(denied)?;
            if input["connection"] != t.checked(&store)?.0.connection {
                return Err(denied());
            }
            t.enable(&store, until, &std::env::current_exe()?)?;
            results.push(json!({"scheduled":t.provider.as_str(),"every_hours":t.entry().every_hours,"until":until}));
        }
        ["pull"] => {
            if args.value("base_url").is_some() || args.flag("all") == args.argument("provider").is_some() {
                return Err(denied());
            }
            let ids = if args.flag("all") {
                ProviderId::ALL.into_iter().filter(|p| target(*p).checked(&store).is_ok()).collect()
            } else {
                vec![selected()?]
            };
            if ids.is_empty() || date(&args, "from")?.zip(date(&args, "to")?).is_some_and(|(a, b)| a > b) {
                return Err(denied());
            }
            let write = input["approved"].is_array();
            if write && input["approved"].as_array().map(Vec::len) != Some(ids.len()) {
                return Err(denied());
            }
            for (i, provider) in ids.into_iter().enumerate() {
                let t = target(provider);
                let binding = t.checked(&store)?.0;
                let approved = if write {
                    let previous = &input["approved"][i];
                    if previous["version"] != binding.version {
                        return Err(denied());
                    }
                    Some(serde_json::from_value::<Vec<String>>(previous["pages"].clone()).map_err(|_| denied())?)
                } else {
                    None
                };
                let result = t.pull(
                    &mut store,
                    Run {
                        scheduled: false,
                        approved: approved.as_deref(),
                        waiter: &RealWaiter::default(),
                        now: chrono::Utc::now(),
                        from: date(&args, "from")?,
                        to: date(&args, "to")?,
                        garmin_date: date(&args, "date")?,
                        root: None,
                    },
                )?;
                results.push(result);
            }
        }
        _ => return Err(denied()),
    }
    Ok(json!({"status":0,"results":results}))
}

pub fn scheduled(argv: &[String]) -> Result<Value> {
    let scheduler = Scheduler::for_this_computer(&ProcessEnvironment)?;
    let result = athleticstandard::runtime::record_sync::run_job(
        argv,
        &scheduler,
        Rc::new(OsSecretStore::for_this_system()),
        &RealWaiter::default(),
        chrono::Utc::now(),
        None,
    )?;
    if !result["report"]["stopped"].is_null() || result["report"]["errors"].as_array().is_some_and(|e| !e.is_empty()) {
        return Err(denied());
    }
    Ok(json!({"saved":true}))
}
