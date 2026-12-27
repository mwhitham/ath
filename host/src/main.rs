//! `ath-host serve`, `setup`, `invite`, `backup`, `restore`, `migrate`,
//! `report-access`, `check-sign-in`, and `version`.

use std::path::PathBuf;
use std::time::Duration;

use ath_host::config::{Config, SETTINGS_VARIABLE};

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
Without --config, it reads them as JSON from the {SETTINGS_VARIABLE} environment variable."
    );
    std::process::exit(2)
}

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1)).cloned()
}

/// The settings, from the file `--config` names or from `ATH_HOST_SETTINGS`.
/// Settings in both places are refused, so the host never runs with settings the
/// operator did not mean.
fn config(args: &[String]) -> Config {
    match (option(args, "--config"), Config::from_environment()) {
        (Some(_), Some(_)) => {
            fail(&format!("the settings are in --config and in {SETTINGS_VARIABLE}; give them in one place"))
        }
        (Some(path), None) => Config::read(&PathBuf::from(path)).unwrap_or_else(|error| fail(&error)),
        (None, Some(settings)) => settings.unwrap_or_else(|error| fail(&error)),
        (None, None) => usage(),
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
async fn backup(config: Config, args: &[String]) {
    let output = PathBuf::from(option(args, "--output").unwrap_or_else(|| usage()));
    let state = ath_host::state(config).await.unwrap_or_else(|error| fail(&error));
    let only = option(args, "--athlete");
    let done =
        ath_host::backup::backup(&state, &output, only.as_deref()).await.unwrap_or_else(|error| fail(&error.message));
    for entry in done {
        ath_host::audit_command(&state, "backup", Some(&entry.athlete_id), true).await;
        println!("{}\t{}\t{}", entry.athlete_id, entry.manifest_digest, entry.file.display());
    }
    // Backups older than the retention setting go, a deleted record's too.
    let removed = ath_host::backup::prune(&output, state.config.backup_retention_days, chrono::Utc::now())
        .unwrap_or_else(|error| fail(&format!("removing old backups: {error}")));
    for file in removed {
        println!("removed\t{}", file.display());
    }
}

/// Bring every athlete's database, or one, to this version's SQL step. Each change
/// keeps a restore copy first; in remote mode, the complete package too (D258).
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
        Some(athlete) => vec![athlete],
        None => state
            .directory
            .all_athletes()
            .await
            .unwrap_or_else(|error| fail(&error.to_string()))
            .into_iter()
            .map(|athlete| athlete.resource_id)
            .collect(),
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
