//! `ath-host serve`, `setup`, `invite`, `backup`, `restore`, `migrate`,
//! `report-access`, `check-sign-in`, and `version`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ath_host::config::{Config, SETTINGS_VARIABLE};

/// Where a container finds its settings file. Images before 3.3.0 started
/// with `serve --config /config/ath-host.json`, so a container set up for one
/// mounts its settings here and names no settings (D412).
const CONTAINER_SETTINGS: &str = "/config/ath-host.json";

fn usage() -> ! {
    eprintln!(
        "usage:
  ath-host serve [--config <file>]
  ath-host setup [--config <file>] --issuer <issuer> --subject <subject> [--name <display name>]
  ath-host invite [--config <file>] [--days <n>]
  ath-host backup [--config <file>] --output <folder> [--athlete <athlete id>]
  ath-host restore [--config <file>] --athlete <athlete id> --package <zip>
  ath-host migrate [--config <file>] --backup <folder> [--athlete <athlete id>]
  ath-host report-access [--config <file>] --from <time> --to <time>
  ath-host check-sign-in [--config <file>]
  ath-host version

Every command except version reads its settings from the file --config names.
Without --config, it reads them as JSON from the {SETTINGS_VARIABLE} environment variable.
With neither, it reads the file {CONTAINER_SETTINGS} if it is there."
    );
    std::process::exit(2)
}

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1)).cloned()
}

/// The settings, from the file `--config` names or from `ATH_HOST_SETTINGS`,
/// or else from [`CONTAINER_SETTINGS`] if that file is there. The host says
/// when it reads that file.
fn config(args: &[String]) -> Config {
    match choose(option(args, "--config"), Config::from_environment(), Path::new(CONTAINER_SETTINGS)) {
        Ok(Some(Chosen { config, fallback })) => {
            if fallback {
                eprintln!("ath-host: reading settings from {CONTAINER_SETTINGS}");
            }
            config
        }
        Ok(None) => usage(),
        Err(error) => fail(&error),
    }
}

/// Settings, and whether they came from the fallback file.
#[derive(Debug)]
struct Chosen {
    config: Config,
    fallback: bool,
}

/// Choose the settings from the file `named` with `--config`, or the
/// `environment` settings, or else the `fallback` file if it is there.
/// Settings in both named places are refused, so the host never runs with
/// settings the operator did not mean. The fallback is read only when neither
/// names settings. `None` means there are no settings anywhere.
fn choose(
    named: Option<String>,
    environment: Option<Result<Config, String>>,
    fallback: &Path,
) -> Result<Option<Chosen>, String> {
    match (named, environment) {
        (Some(_), Some(_)) => {
            Err(format!("the settings are in --config and in {SETTINGS_VARIABLE}; give them in one place"))
        }
        (Some(path), None) => Ok(Some(Chosen { config: Config::read(&PathBuf::from(path))?, fallback: false })),
        (None, Some(settings)) => Ok(Some(Chosen { config: settings?, fallback: false })),
        (None, None) if fallback.exists() => Ok(Some(Chosen { config: Config::read(fallback)?, fallback: true })),
        (None, None) => Ok(None),
    }
}

fn fail(message: &str) -> ! {
    eprintln!("ath-host: {message}");
    std::process::exit(1)
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") | Some("--version") => println!("ath-host {}", ath_host::version()),
        Some("serve") => serve(config(&args)).await,
        Some("setup") => setup(config(&args), &args).await,
        Some("invite") => invite(config(&args), &args).await,
        Some("backup") => backup(config(&args), &args).await,
        Some("restore") => restore(config(&args), &args).await,
        Some("migrate") => migrate(config(&args), &args).await,
        Some("check-sign-in") => check_sign_in(config(&args)).await,
        Some("report-access") => report_access(config(&args), &args).await,
        _ => usage(),
    }
}

async fn serve(config: Config) {
    std::fs::create_dir_all(&config.data_directory).unwrap_or_else(|error| fail(&error.to_string()));
    // One host process owns a data folder: in directory mode it holds the records.
    let lock = std::fs::File::create(config.data_directory.join(".ath-host.lock"))
        .unwrap_or_else(|error| fail(&error.to_string()));
    if lock.try_lock().is_err() {
        fail("another ath-host is using this data folder");
    }
    let listen = config.listen.clone();
    // Watch for a stop before listening, so an early one is not missed.
    let stop = stop_requested();
    let state = ath_host::start(config).await.unwrap_or_else(|error| fail(&error));
    let sweeper = state.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            sweeper.storage.sweep_idle();
        }
    });
    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .unwrap_or_else(|error| fail(&format!("cannot listen on {listen}: {error}")));
    let opened = listener.local_addr().map(|address| address.to_string()).unwrap_or(listen);
    eprintln!("ath-host {} listening on {opened}", ath_host::version());
    let stop = async move {
        stop.await;
        eprintln!("ath-host is stopping: it takes no new connections and finishes the requests it has");
    };
    ath_host::serve_until(listener, state, stop).await.unwrap_or_else(|error| fail(&error.to_string()));
    eprintln!("ath-host stopped");
    drop(lock);
}

/// Resolves when the host is asked to stop: by Ctrl-C (SIGINT) in a terminal, or by
/// SIGTERM, which service managers and container platforms send. Railway sends only
/// SIGTERM, and Docker sends it by default.
#[cfg(unix)]
fn stop_requested() -> impl std::future::Future<Output = ()> {
    use tokio::signal::unix::{signal, SignalKind};
    let watch = |kind| signal(kind).unwrap_or_else(|error| fail(&format!("cannot watch for a stop signal: {error}")));
    let mut interrupt = watch(SignalKind::interrupt());
    let mut terminate = watch(SignalKind::terminate());
    async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
    }
}

/// Resolves when the host is asked to stop by Ctrl-C. Windows has no SIGTERM.
#[cfg(not(unix))]
fn stop_requested() -> impl std::future::Future<Output = ()> {
    let mut interrupt = tokio::signal::windows::ctrl_c()
        .unwrap_or_else(|error| fail(&format!("cannot watch for a stop signal: {error}")));
    async move {
        interrupt.recv().await;
    }
}

/// Claim the first owner, once, on the machine (D260): create their record.
async fn setup(config: Config, args: &[String]) {
    let issuer = option(args, "--issuer").unwrap_or_else(|| usage());
    let subject = option(args, "--subject").unwrap_or_else(|| usage());
    let state = ath_host::state(config).await.unwrap_or_else(|error| fail(&error));
    let claimed = state
        .directory
        .set_setting_once("first_owner", &format!("{issuer}\n{subject}"))
        .await
        .unwrap_or_else(|error| fail(&error.to_string()));
    if !claimed {
        fail("this host already has its first owner; use ath-host invite for more athletes");
    }
    let principal = state
        .directory
        .principal(&issuer, &subject, option(args, "--name").as_deref())
        .await
        .unwrap_or_else(|error| fail(&error.to_string()));
    let athlete = state
        .directory
        .create_athlete(&principal.principal_id, option(args, "--name").as_deref())
        .await
        .unwrap_or_else(|error| fail(&error.to_string()));
    state.storage.create(&athlete.resource_id).await.unwrap_or_else(|error| fail(&error.to_string()));
    ath_host::audit_command(&state, "setup", Some(&athlete.resource_id), false).await;
    println!("{}", athlete.resource_id);
}

/// An invitation code that lets one person create their own record.
async fn invite(config: Config, args: &[String]) {
    let days: i64 = option(args, "--days").map(|days| days.parse().unwrap_or_else(|_| usage())).unwrap_or(7);
    let state = ath_host::state(config).await.unwrap_or_else(|error| fail(&error));
    let offer = state
        .directory
        .create_athlete_invitation("operator", days.clamp(1, 90) * 24 * 3600)
        .await
        .unwrap_or_else(|error| fail(&error.to_string()));
    ath_host::audit_command(&state, "invite", None, false).await;
    println!("{}\nexpires {}", offer.code, offer.expires_at);
}

/// Back up every athlete's complete package, each checked by a trial restore.
/// Each backup is printed and logged when it ends. A failed one is named on
/// standard error, and the others go on. The cleanup always runs, and goes on
/// past a folder it cannot clean. The command fails if any backup failed or
/// any folder could not be cleaned (D410).
async fn backup(config: Config, args: &[String]) {
    use ath_host::backup;
    let output = PathBuf::from(option(args, "--output").unwrap_or_else(|| usage()));
    let only = option(args, "--athlete");
    let locks = backup::take_data_folder(&config).unwrap_or_else(|error| fail(&error));
    let state = ath_host::state(config).await.unwrap_or_else(|error| fail(&error));
    // What a backup that stopped partway left in the data folder.
    backup::clear(&state);
    let plan = match backup::plan(&state, only.as_deref()).await {
        Ok(plan) => plan,
        Err(error) => {
            backup::clear(&state);
            fail(&error.message)
        }
    };
    for skipped in &plan.skipped {
        println!("skipped\t{}\t{}", skipped.athlete_id, skipped.reason);
    }
    let now = chrono::Utc::now();
    let stamp = backup::stamp(now);
    let mut failed = Vec::new();
    for athlete in &plan.athletes {
        match backup::backup_one(&state, &output, athlete, &stamp).await {
            Ok(entry) => {
                ath_host::audit_command(&state, "backup", Some(&entry.athlete_id), true).await;
                println!("{}\t{}\t{}", entry.athlete_id, entry.manifest_digest, entry.file.display());
            }
            Err(failure) => {
                // A backup that read the record before it failed names every category.
                ath_host::audit_command(&state, "backup-failed", Some(&failure.athlete_id), failure.read_record).await;
                eprintln!("failed\t{}\t{}", failure.athlete_id, failure.error.message);
                failed.push(failure.athlete_id);
            }
        }
    }
    // Backups older than the retention setting go, a deleted record's too.
    // The newest backup of each record on the host stays.
    let pruned = backup::prune(&output, state.config.backup_retention_days, now, &plan.live);
    backup::clear(&state);
    drop(locks);
    for file in &pruned.removed {
        println!("removed\t{}", file.display());
    }
    for file in &pruned.kept {
        println!("kept\t{}", file.display());
    }
    for (path, error) in &pruned.left {
        eprintln!("not cleaned\t{}\t{error}", path.display());
    }
    let backups_failed = format!(
        "{} of {} backups failed, each named above. The newest earlier backup of each is kept until a backup works",
        failed.len(),
        plan.athletes.len()
    );
    let cleanup =
        "cleanup could not clean each folder or file named above, for the reason given. It cleaned the others";
    match (failed.is_empty(), pruned.left.is_empty()) {
        (true, true) => {}
        (false, true) => fail(&backups_failed),
        (true, false) => fail(&format!("the {cleanup}")),
        (false, false) => fail(&format!("{backups_failed}. The {cleanup}")),
    }
}

/// Bring every athlete's database, or one, to this version's SQL step. Each change
/// keeps a restore copy first; in remote mode, the complete package too (D258).
/// A copy whose deletion is not finished is left out, and named (D401).
async fn migrate(config: Config, args: &[String]) {
    let backup = PathBuf::from(option(args, "--backup").unwrap_or_else(|| usage()));
    std::fs::create_dir_all(&config.data_directory).unwrap_or_else(|error| fail(&error.to_string()));
    let lock = std::fs::File::create(config.data_directory.join(".ath-host.lock"))
        .unwrap_or_else(|error| fail(&error.to_string()));
    if lock.try_lock().is_err() {
        fail("stop ath-host before migrating: it is using this data folder");
    }
    let state = ath_host::state(config).await.unwrap_or_else(|error| fail(&error));
    let athletes = match option(args, "--athlete") {
        Some(athlete) => {
            if state.directory.deleting(&athlete).await.unwrap_or_else(|error| fail(&error.to_string())) {
                fail(&format!(
                    "athlete {athlete} is not migrated: the athlete deleted it, and its deletion is not finished. The host finishes it after it starts, or the athlete finishes it on the account page"
                ));
            }
            vec![athlete]
        }
        None => {
            for athlete in ath_host::backup::being_deleted(&state).await.unwrap_or_else(|error| fail(&error.message)) {
                println!("skipped\t{athlete}\t{}", ath_host::backup::DELETION_NOT_FINISHED);
            }
            state
                .directory
                .all_athletes()
                .await
                .unwrap_or_else(|error| fail(&error.to_string()))
                .into_iter()
                .map(|athlete| athlete.resource_id)
                .collect()
        }
    };
    for athlete in athletes {
        let done =
            state.storage.migrate(&athlete, &backup).await.unwrap_or_else(|error| fail(&format!("{athlete}: {error}")));
        ath_host::audit_command(&state, "migrate", Some(&athlete), done.restore_copy.is_some()).await;
        match (&done.restore_copy, &done.package) {
            (None, _) => println!("{athlete}\talready at SQL step {}", done.to_step),
            (Some(copy), package) => println!(
                "{athlete}\tSQL step {} to {}\trestore copy {}{}{}",
                done.from_step,
                done.to_step,
                copy.display(),
                package.as_ref().map(|zip| format!("\tpackage {}", zip.display())).unwrap_or_default(),
                if done.routes_moved > 0 { format!("\troutes moved {}", done.routes_moved) } else { String::new() }
            ),
        }
    }
    drop(lock);
}

/// Restore one athlete from a backup, then reapply later erasures.
async fn restore(config: Config, args: &[String]) {
    let athlete = option(args, "--athlete").unwrap_or_else(|| usage());
    let package = PathBuf::from(option(args, "--package").unwrap_or_else(|| usage()));
    let bytes =
        std::fs::read(&package).unwrap_or_else(|error| fail(&format!("cannot read {}: {error}", package.display())));
    // A restore replaces a record's files, so the host must not be serving them.
    std::fs::create_dir_all(&config.data_directory).unwrap_or_else(|error| fail(&error.to_string()));
    let lock = std::fs::File::create(config.data_directory.join(".ath-host.lock"))
        .unwrap_or_else(|error| fail(&error.to_string()));
    if lock.try_lock().is_err() {
        fail("stop ath-host before restoring: it is using this data folder");
    }
    let state = ath_host::state(config).await.unwrap_or_else(|error| fail(&error));
    let revision = ath_host::backup::restore_athlete(&state, &athlete, &bytes)
        .await
        .unwrap_or_else(|error| fail(&error.to_string()));
    ath_host::audit_command(&state, "restore", Some(&athlete), true).await;
    println!("restored {athlete} at database revision {revision}");
}

/// Read the sign-in provider's published settings and say what Claude or
/// ChatGPT would refuse (spec section 15.1). Exits 1 when anything would be
/// refused.
async fn check_sign_in(config: ath_host::config::Config) {
    let findings = tokio::task::spawn_blocking(move || ath_host::connector::check::check_sign_in(&config))
        .await
        .unwrap_or_else(|error| fail(&error.to_string()));
    println!("{}", ath_host::connector::check::render(&findings));
    if findings.iter().any(|finding| !finding.ok) {
        std::process::exit(1);
    }
}

/// List which athletes' data was read from `--from` to `--to`, and which data
/// categories, for a breach notice (spec section 15.4). A date alone covers
/// its whole day.
async fn report_access(config: Config, args: &[String]) {
    let window = |name: &str, end: bool| {
        let text = option(args, name).unwrap_or_else(|| usage());
        ath_host::report::window_time(&text, end).unwrap_or_else(|error| fail(&error))
    };
    let (from, to) = (window("--from", false), window("--to", true));
    let state = ath_host::state(config).await.unwrap_or_else(|error| fail(&error));
    let reached = ath_host::report::report_access(&state, &from, &to).await.unwrap_or_else(|error| fail(&error));
    ath_host::audit_command(&state, "report-access", None, false).await;
    println!("{}", ath_host::report::render(&reached));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with a settings file in it, and a file that is not valid
    /// settings, to show which one is read.
    fn files() -> (PathBuf, PathBuf, PathBuf) {
        let folder = std::env::temp_dir().join(format!("ath-host-settings-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&folder).unwrap();
        let settings = serde_json::json!({
            "listen": "127.0.0.1:0",
            "public_url": "https://records.example.org",
            "data_directory": "data",
            "storage": { "kind": "directory" },
            "sign_in": { "issuer": "https://sign-in.example.org", "audience": "https://records.example.org" },
            "operator_disclosure": "A test host.",
        });
        let good = folder.join("ath-host.json");
        std::fs::write(&good, settings.to_string()).unwrap();
        let broken = folder.join("broken.json");
        std::fs::write(&broken, "not settings").unwrap();
        (folder, good, broken)
    }

    fn environment(folder: &Path) -> Option<Result<Config, String>> {
        Some(Config::read(&folder.join("ath-host.json")))
    }

    /// With neither `--config` nor `ATH_HOST_SETTINGS`, the host reads the
    /// container's settings file, and says so.
    #[test]
    fn without_named_settings_the_container_file_is_read() {
        let (folder, good, _) = files();
        let chosen = choose(None, None, &good).unwrap().expect("settings");
        assert!(chosen.fallback);
        assert_eq!(chosen.config.public_url, "https://records.example.org");
        assert_eq!(chosen.config.data_directory, folder.join("data"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Settings named in either place win, and the container file is not
    /// read: a broken one makes no difference.
    #[test]
    fn named_settings_win_and_the_container_file_is_not_read() {
        let (folder, good, broken) = files();
        let chosen = choose(None, environment(&folder), &broken).unwrap().expect("settings");
        assert!(!chosen.fallback);
        let chosen = choose(Some(good.display().to_string()), None, &broken).unwrap().expect("settings");
        assert!(!chosen.fallback);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Settings in both named places are still refused.
    #[test]
    fn settings_in_both_named_places_are_refused() {
        let (folder, good, _) = files();
        let refused = choose(Some(good.display().to_string()), environment(&folder), &good).unwrap_err();
        assert_eq!(refused, "the settings are in --config and in ATH_HOST_SETTINGS; give them in one place");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// With no settings anywhere there is nothing to choose, so the host
    /// prints its usage. A container file that is not valid names itself.
    #[test]
    fn without_any_settings_there_is_nothing_to_choose() {
        let (folder, _, broken) = files();
        assert!(choose(None, None, &folder.join("missing.json")).unwrap().is_none());
        let refused = choose(None, None, &broken).unwrap_err();
        assert!(refused.contains("broken.json") && refused.contains("not a valid configuration"), "{refused}");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
