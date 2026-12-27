//! Scheduled pulls and login items through the computer's own scheduler (D356,
//! spec section 15.2).
//!
//! `ath sync on <provider>` adds one entry that runs
//! `ath pull <provider> --yes --file <database>` every few hours:
//!
//! - macOS: a launchd agent in `~/Library/LaunchAgents`, loaded with
//!   `launchctl bootstrap`.
//! - Linux: a systemd user service and timer in `~/.config/systemd/user`,
//!   started with `systemctl --user enable --now`.
//! - Windows: a Task Scheduler task under `AthleticStandard\`, made with
//!   `schtasks /Create`.
//!
//! The scheduler itself survives restarts and sleep, and the athlete can see
//! and remove each entry with the system's own tools. `ath` keeps no list of
//! its own: `ath sync status` reads the entries back from the scheduler.
//!
//! `ath mcp link` adds a [`LoginItem`] the same way: a program the scheduler
//! starts when the athlete logs in, and starts again when it ends with a
//! failure. It is a launchd agent that runs at load and is kept alive, a
//! systemd user service wanted by the user's default target, or a Task
//! Scheduler task with a logon trigger.
//!
//! `ATH_SCHEDULER_FOLDER` points the scheduler at a folder instead, where
//! each entry is a JSON file and no system tool runs. Tests use it, so they
//! never touch the real scheduler.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::Environment;
use crate::error::{Error, Result};

/// The environment variable that points the scheduler at a folder of JSON
/// entries, for tests.
pub const SCHEDULER_FOLDER_VARIABLE: &str = "ATH_SCHEDULER_FOLDER";

/// Hours between scheduled pulls.
pub const EVERY_HOURS: u32 = 6;

/// The start of every entry's name.
pub const LABEL_PREFIX: &str = "org.athleticstandard.sync.";

/// The Task Scheduler folder entries live in on Windows.
const TASK_FOLDER: &str = "AthleticStandard";

/// One scheduled pull.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The entry's name in the scheduler.
    pub label: String,
    pub provider: String,
    /// The database the pull writes into.
    pub database: String,
    pub every_hours: u32,
}

impl Entry {
    pub fn new(provider: &str, database: &Path) -> Entry {
        let database = database.display().to_string();
        let digest: String =
            Sha256::digest(database.as_bytes()).iter().take(5).map(|byte| format!("{byte:02x}")).collect();
        Entry {
            label: format!("{LABEL_PREFIX}{provider}.{digest}"),
            provider: provider.into(),
            database,
            every_hours: EVERY_HOURS,
        }
    }

    /// The words after the program name.
    pub fn arguments(&self) -> Vec<String> {
        vec!["pull".into(), self.provider.clone(), "--yes".into(), "--file".into(), self.database.clone()]
    }

    /// The command as a person reads it.
    pub fn command(&self) -> String {
        format!("ath pull {} --yes --file {}", self.provider, self.database)
    }
}

/// A program the scheduler starts when the athlete logs in, and starts again
/// when it ends with a failure. It stays stopped when it ends on purpose, with
/// exit status 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginItem {
    /// The item's name in the scheduler.
    pub label: String,
    /// The words after the program name.
    pub arguments: Vec<String>,
    /// What the item does, in the scheduler's own description of it.
    pub description: String,
    /// The command that removes the item, for the scheduler's description.
    pub remove_with: String,
    /// Settings the program reads from its environment that a login item may
    /// not be given, such as `XDG_CONFIG_HOME`.
    #[serde(default)]
    pub environment: Vec<(String, String)>,
}

impl LoginItem {
    /// The command as a person reads it.
    pub fn command(&self) -> String {
        format!("ath {}", self.arguments.join(" "))
    }
}

/// The end of a refusal about a login item.
const LOGIN_ITEM_UNCHANGED: &str = "the login item was not changed";

/// The computer's scheduler, or a test folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scheduler {
    Folder(PathBuf),
    Launchd { agents: PathBuf, logs: PathBuf },
    Systemd { units: PathBuf },
    TaskScheduler,
}

fn home(env: &dyn Environment) -> Result<PathBuf> {
    env.var("HOME")
        .or_else(|| env.var("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| Error::refused("the home folder is not known, so no scheduled pull was changed"))
}

impl Scheduler {
    /// The scheduler of this computer, or the test folder the environment names.
    pub fn for_this_computer(env: &dyn Environment) -> Result<Scheduler> {
        if let Some(folder) = env.var(SCHEDULER_FOLDER_VARIABLE).filter(|folder| !folder.is_empty()) {
            return Ok(Scheduler::Folder(PathBuf::from(folder)));
        }
        if cfg!(target_os = "macos") {
            let home = home(env)?;
            return Ok(Scheduler::Launchd {
                agents: home.join("Library/LaunchAgents"),
                logs: home.join("Library/Logs/athleticstandard"),
            });
        }
        if cfg!(windows) {
            return Ok(Scheduler::TaskScheduler);
        }
        let config = env.var("XDG_CONFIG_HOME").filter(|path| !path.is_empty()).map(PathBuf::from);
        let config = match config {
            Some(config) => config,
            None => home(env)?.join(".config"),
        };
        Ok(Scheduler::Systemd { units: config.join("systemd/user") })
    }

    /// The scheduler's name, for messages.
    pub fn name(&self) -> &'static str {
        match self {
            Scheduler::Folder(_) => "the test scheduler folder",
            Scheduler::Launchd { .. } => "launchd",
            Scheduler::Systemd { .. } => "a systemd user timer",
            Scheduler::TaskScheduler => "Task Scheduler",
        }
    }

    /// Add an entry that runs `program` with the entry's arguments.
    pub fn install(&self, entry: &Entry, program: &Path) -> Result<()> {
        match self {
            Scheduler::Folder(folder) => {
                std::fs::create_dir_all(folder)?;
                let value = serde_json::json!({
                    "entry": entry,
                    "program": program.display().to_string(),
                    "arguments": entry.arguments(),
                });
                std::fs::write(folder.join(format!("{}.json", entry.label)), format!("{value:#}\n"))?;
                Ok(())
            }
            Scheduler::Launchd { agents, logs } => {
                std::fs::create_dir_all(agents)?;
                std::fs::create_dir_all(logs)?;
                let plist = agents.join(format!("{}.plist", entry.label));
                let log = logs.join(format!("{}.log", entry.label));
                std::fs::write(&plist, launchd_plist(entry, program, &log))?;
                let target = format!("gui/{}", user_id()?);
                if let Err(error) = run("launchctl", &["bootstrap", &target, &plist.display().to_string()]) {
                    let _ = std::fs::remove_file(&plist);
                    return Err(error);
                }
                Ok(())
            }
            Scheduler::Systemd { units } => {
                std::fs::create_dir_all(units)?;
                let (service, timer) = systemd_units(entry, program);
                std::fs::write(units.join(format!("{}.service", entry.label)), service)?;
                std::fs::write(units.join(format!("{}.timer", entry.label)), timer)?;
                run("systemctl", &["--user", "daemon-reload"])?;
                run("systemctl", &["--user", "enable", "--now", &format!("{}.timer", entry.label)])
            }
            Scheduler::TaskScheduler => {
                let arguments = schtasks_create(entry, program);
                let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                run("schtasks", &arguments)
            }
        }
    }

    /// Remove an entry. An entry that is already gone is not an error.
    pub fn remove(&self, entry: &Entry) -> Result<()> {
        match self {
            Scheduler::Folder(folder) => {
                let _ = std::fs::remove_file(folder.join(format!("{}.json", entry.label)));
                Ok(())
            }
            Scheduler::Launchd { agents, .. } => {
                let target = format!("gui/{}/{}", user_id()?, entry.label);
                let _ = run("launchctl", &["bootout", &target]);
                let _ = std::fs::remove_file(agents.join(format!("{}.plist", entry.label)));
                Ok(())
            }
            Scheduler::Systemd { units } => {
                let _ = run("systemctl", &["--user", "disable", "--now", &format!("{}.timer", entry.label)]);
                let _ = std::fs::remove_file(units.join(format!("{}.timer", entry.label)));
                let _ = std::fs::remove_file(units.join(format!("{}.service", entry.label)));
                run("systemctl", &["--user", "daemon-reload"])
            }
            Scheduler::TaskScheduler => {
                let name = format!("{TASK_FOLDER}\\{}", entry.label);
                run("schtasks", &["/Delete", "/TN", &name, "/F"])
            }
        }
    }

    /// Every scheduled pull `ath` added, read back from the scheduler.
    pub fn list(&self) -> Result<Vec<Entry>> {
        let mut entries = match self {
            Scheduler::Folder(folder) => read_named(folder, ".json", |text| {
                serde_json::from_str::<serde_json::Value>(text)
                    .ok()
                    .and_then(|value| serde_json::from_value(value["entry"].clone()).ok())
            })?,
            Scheduler::Launchd { agents, .. } => read_named(agents, ".plist", parse_plist)?,
            Scheduler::Systemd { units } => read_named(units, ".service", parse_service)?,
            Scheduler::TaskScheduler => list_tasks()?,
        };
        entries.sort_by(|left, right| (&left.provider, &left.database).cmp(&(&right.provider, &right.database)));
        Ok(entries)
    }

    /// The name of a login item's kind on this scheduler, for messages.
    pub fn login_item_name(&self) -> &'static str {
        match self {
            Scheduler::Folder(_) => "the test scheduler folder",
            Scheduler::Launchd { .. } => "a launchd agent",
            Scheduler::Systemd { .. } => "a systemd user service",
            Scheduler::TaskScheduler => "a Task Scheduler task",
        }
    }

    /// Add a login item that runs `program` with the item's arguments, and
    /// start it now. An item with the same label is replaced, and its program
    /// is stopped first.
    pub fn add_login_item(&self, item: &LoginItem, program: &Path) -> Result<()> {
        let _ = self.remove_login_item(&item.label);
        match self {
            Scheduler::Folder(folder) => {
                std::fs::create_dir_all(folder)?;
                let value = serde_json::json!({
                    "login_item": item,
                    "program": program.display().to_string(),
                    "running": true,
                    "starts": 1,
                });
                std::fs::write(folder.join(format!("{}.json", item.label)), format!("{value:#}\n"))?;
                Ok(())
            }
            Scheduler::Launchd { agents, logs } => {
                std::fs::create_dir_all(agents)?;
                std::fs::create_dir_all(logs)?;
                let plist = agents.join(format!("{}.plist", item.label));
                let log = logs.join(format!("{}.log", item.label));
                std::fs::write(&plist, launchd_login_plist(item, program, &log))?;
                let target = format!("gui/{}", user_id()?);
                let loaded =
                    run_for("launchctl", &["bootstrap", &target, &plist.display().to_string()], LOGIN_ITEM_UNCHANGED);
                if let Err(error) = loaded {
                    let _ = std::fs::remove_file(&plist);
                    return Err(error);
                }
                Ok(())
            }
            Scheduler::Systemd { units } => {
                std::fs::create_dir_all(units)?;
                let unit = format!("{}.service", item.label);
                std::fs::write(units.join(&unit), systemd_login_unit(item, program))?;
                let started = run_for("systemctl", &["--user", "daemon-reload"], LOGIN_ITEM_UNCHANGED)
                    .and_then(|_| run_for("systemctl", &["--user", "enable", &unit], LOGIN_ITEM_UNCHANGED))
                    .and_then(|_| run_for("systemctl", &["--user", "restart", &unit], LOGIN_ITEM_UNCHANGED));
                if let Err(error) = started {
                    let _ = run_for("systemctl", &["--user", "disable", &unit], LOGIN_ITEM_UNCHANGED);
                    let _ = std::fs::remove_file(units.join(&unit));
                    return Err(error);
                }
                Ok(())
            }
            Scheduler::TaskScheduler => {
                let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
                    (Ok(domain), Ok(name)) if !domain.is_empty() && !name.is_empty() => {
                        Some(format!("{domain}\\{name}"))
                    }
                    (_, Ok(name)) if !name.is_empty() => Some(name),
                    _ => None,
                };
                let file = std::env::temp_dir().join(format!("ath-login-item-{}.xml", uuid::Uuid::now_v7().simple()));
                let host = console_host(std::env::var("SystemRoot").ok().as_deref());
                std::fs::write(&file, utf16_with_mark(&task_xml(item, program, user.as_deref(), &host)))?;
                let name = format!("{TASK_FOLDER}\\{}", item.label);
                let path = file.display().to_string();
                let made = run_for("schtasks", &["/Create", "/TN", &name, "/XML", &path, "/F"], LOGIN_ITEM_UNCHANGED);
                let _ = std::fs::remove_file(&file);
                made?;
                if let Err(error) = run_for("schtasks", &["/Run", "/TN", &name], LOGIN_ITEM_UNCHANGED) {
                    let _ = run_for("schtasks", &["/Delete", "/TN", &name, "/F"], LOGIN_ITEM_UNCHANGED);
                    return Err(error);
                }
                Ok(())
            }
        }
    }

    /// Stop a login item's program and remove the item. An item that is
    /// already gone is not an error.
    pub fn remove_login_item(&self, label: &str) -> Result<()> {
        match self {
            Scheduler::Folder(folder) => {
                let _ = std::fs::remove_file(folder.join(format!("{label}.json")));
                Ok(())
            }
            Scheduler::Launchd { agents, .. } => {
                let plist = agents.join(format!("{label}.plist"));
                let target = format!("gui/{}/{label}", user_id()?);
                let _ = run_for("launchctl", &["bootout", &target], LOGIN_ITEM_UNCHANGED);
                match std::fs::remove_file(&plist) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
                    _ => Ok(()),
                }
            }
            Scheduler::Systemd { units } => {
                let unit = format!("{label}.service");
                if !units.join(&unit).exists() {
                    return Ok(());
                }
                let _ = run_for("systemctl", &["--user", "disable", "--now", &unit], LOGIN_ITEM_UNCHANGED);
                std::fs::remove_file(units.join(&unit))?;
                run_for("systemctl", &["--user", "daemon-reload"], LOGIN_ITEM_UNCHANGED)
            }
            Scheduler::TaskScheduler => {
                if !self.has_login_item(label) {
                    return Ok(());
                }
                let name = format!("{TASK_FOLDER}\\{label}");
                let _ = run_for("schtasks", &["/End", "/TN", &name], LOGIN_ITEM_UNCHANGED);
                run_for("schtasks", &["/Delete", "/TN", &name, "/F"], LOGIN_ITEM_UNCHANGED)
            }
        }
    }

    /// Stop a login item's program now, and keep the item, so it starts again
    /// at the next login or with [`Scheduler::start_login_item`]. An item that
    /// is not there, or not running, is not an error.
    pub fn stop_login_item(&self, label: &str) -> Result<()> {
        match self {
            Scheduler::Folder(folder) => mark_folder_item(folder, label, |item| item["running"] = false.into()),
            // launchd forgets the job, and loads its file again at the next login.
            Scheduler::Launchd { .. } => {
                let target = format!("gui/{}/{label}", user_id()?);
                let _ = run_for("launchctl", &["bootout", &target], LOGIN_ITEM_UNCHANGED);
                Ok(())
            }
            Scheduler::Systemd { .. } => {
                run_for("systemctl", &["--user", "stop", &format!("{label}.service")], LOGIN_ITEM_UNCHANGED)
            }
            Scheduler::TaskScheduler => {
                let _ = run_for("schtasks", &["/End", "/TN", &format!("{TASK_FOLDER}\\{label}")], LOGIN_ITEM_UNCHANGED);
                Ok(())
            }
        }
    }

    /// Start a login item's program now, as at login.
    pub fn start_login_item(&self, label: &str) -> Result<()> {
        match self {
            Scheduler::Folder(folder) => mark_folder_item(folder, label, |item| {
                item["running"] = true.into();
                item["starts"] = (item["starts"].as_u64().unwrap_or(0) + 1).into();
            }),
            Scheduler::Launchd { agents, .. } => {
                let uid = user_id()?;
                let plist = agents.join(format!("{label}.plist")).display().to_string();
                // A job launchd still holds is started again; one it forgot is
                // loaded from its file, which starts it.
                if run_for("launchctl", &["kickstart", &format!("gui/{uid}/{label}")], LOGIN_ITEM_UNCHANGED).is_ok() {
                    return Ok(());
                }
                run_for("launchctl", &["bootstrap", &format!("gui/{uid}"), &plist], LOGIN_ITEM_UNCHANGED)
            }
            Scheduler::Systemd { .. } => {
                run_for("systemctl", &["--user", "start", &format!("{label}.service")], LOGIN_ITEM_UNCHANGED)
            }
            Scheduler::TaskScheduler => {
                run_for("schtasks", &["/Run", "/TN", &format!("{TASK_FOLDER}\\{label}")], LOGIN_ITEM_UNCHANGED)
            }
        }
    }

    /// Stop a login item's program and start it again, so it runs the program
    /// file as it is now, such as after an update.
    pub fn restart_login_item(&self, label: &str) -> Result<()> {
        match self {
            Scheduler::Launchd { agents, .. } => {
                let uid = user_id()?;
                let target = format!("gui/{uid}/{label}");
                if run_for("launchctl", &["kickstart", "-k", &target], LOGIN_ITEM_UNCHANGED).is_ok() {
                    return Ok(());
                }
                let plist = agents.join(format!("{label}.plist")).display().to_string();
                run_for("launchctl", &["bootstrap", &format!("gui/{uid}"), &plist], LOGIN_ITEM_UNCHANGED)
            }
            Scheduler::Systemd { .. } => {
                run_for("systemctl", &["--user", "restart", &format!("{label}.service")], LOGIN_ITEM_UNCHANGED)
            }
            Scheduler::Folder(_) | Scheduler::TaskScheduler => {
                self.stop_login_item(label)?;
                self.start_login_item(label)
            }
        }
    }

    /// True when the scheduler holds a login item with this label.
    pub fn has_login_item(&self, label: &str) -> bool {
        match self {
            Scheduler::Folder(folder) => folder.join(format!("{label}.json")).is_file(),
            Scheduler::Launchd { agents, .. } => agents.join(format!("{label}.plist")).is_file(),
            Scheduler::Systemd { units } => units.join(format!("{label}.service")).is_file(),
            Scheduler::TaskScheduler => Command::new("schtasks")
                .args(["/Query", "/TN", &format!("{TASK_FOLDER}\\{label}")])
                .output()
                .is_ok_and(|output| output.status.success()),
        }
    }
}

/// Change a login item in the test folder. An item that is not there is left.
fn mark_folder_item(folder: &Path, label: &str, change: impl FnOnce(&mut serde_json::Value)) -> Result<()> {
    let path = folder.join(format!("{label}.json"));
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(()) };
    let mut item: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| Error::other(format!("{} is not valid: {error}", path.display())))?;
    change(&mut item);
    std::fs::write(&path, format!("{item:#}\n"))?;
    Ok(())
}

/// The launchd agent for a login item: it runs at load, which is each login,
/// and launchd starts it again when it ends with a failure.
pub fn launchd_login_plist(item: &LoginItem, program: &Path, log: &Path) -> String {
    let mut arguments = format!("    <string>{}</string>\n", xml(&program.display().to_string()));
    for argument in &item.arguments {
        arguments.push_str(&format!("    <string>{}</string>\n", xml(argument)));
    }
    let mut environment = String::new();
    if !item.environment.is_empty() {
        environment.push_str("  <key>EnvironmentVariables</key>\n  <dict>\n");
        for (name, value) in &item.environment {
            environment.push_str(&format!("    <key>{}</key>\n    <string>{}</string>\n", xml(name), xml(value)));
        }
        environment.push_str("  </dict>\n");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \x20 <key>Label</key>\n  <string>{label}</string>\n\
         \x20 <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n\
         {environment}\
         \x20 <key>RunAtLoad</key>\n  <true/>\n\
         \x20 <key>KeepAlive</key>\n  <dict>\n    <key>SuccessfulExit</key>\n    <false/>\n  </dict>\n\
         \x20 <key>ThrottleInterval</key>\n  <integer>30</integer>\n\
         \x20 <key>StandardOutPath</key>\n  <string>{log}</string>\n\
         \x20 <key>StandardErrorPath</key>\n  <string>{log}</string>\n\
         </dict>\n</plist>\n",
        label = xml(&item.label),
        log = xml(&log.display().to_string()),
    )
}

/// The systemd user service for a login item. The user's default target
/// starts it at login, and systemd starts it again after a failure.
pub fn systemd_login_unit(item: &LoginItem, program: &Path) -> String {
    let mut command = quoted(&program.display().to_string());
    for argument in &item.arguments {
        command.push(' ');
        command.push_str(&quoted(argument));
    }
    let environment: String = item
        .environment
        .iter()
        .map(|(name, value)| format!("Environment={}\n", quoted(&format!("{name}={value}"))))
        .collect();
    format!(
        "# Added by Athletic Standard. Remove it with {remove}.\n\
         [Unit]\nDescription=Athletic Standard: {description}\n\n\
         [Service]\nType=simple\nExecStart={command}\n{environment}Restart=on-failure\nRestartSec=30\n\n\
         [Install]\nWantedBy=default.target\n",
        remove = item.remove_with,
        description = item.description,
    )
}

/// The Task Scheduler task for a login item: a logon trigger for this user, no
/// time limit, and a restart after a failure.
///
/// `ath` is a console program, and Windows gives a console program that a task
/// starts at login a console window of its own, which closes the program when
/// the athlete closes it. So the task starts `conhost.exe --headless`, the
/// console host with no window, and it starts `program`. That is the same for
/// a program npm installed and one from the release archive.
pub fn task_xml(item: &LoginItem, program: &Path, user: Option<&str>, console_host: &Path) -> String {
    let mut arguments = vec!["--headless".to_string(), format!("\"{}\"", program.display())];
    arguments.extend(item.arguments.iter().map(|argument| {
        if argument.contains(' ') {
            format!("\"{argument}\"")
        } else {
            argument.clone()
        }
    }));
    // A logon trigger for this user alone needs no administrator rights.
    let user_id = user.map(|user| format!("      <UserId>{}</UserId>\n", xml(user))).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
         \x20 <RegistrationInfo>\n    <Description>Athletic Standard: {description}. Remove it with {remove}.</Description>\n  </RegistrationInfo>\n\
         \x20 <Triggers>\n    <LogonTrigger>\n      <Enabled>true</Enabled>\n{user_id}    </LogonTrigger>\n  </Triggers>\n\
         \x20 <Principals>\n    <Principal id=\"Author\">\n{user_id}      <LogonType>InteractiveToken</LogonType>\n      <RunLevel>LeastPrivilege</RunLevel>\n    </Principal>\n  </Principals>\n\
         \x20 <Settings>\n\
         \x20   <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
         \x20   <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
         \x20   <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
         \x20   <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n\
         \x20   <RestartOnFailure>\n      <Interval>PT1M</Interval>\n      <Count>999</Count>\n    </RestartOnFailure>\n\
         \x20   <StartWhenAvailable>true</StartWhenAvailable>\n\
         \x20   <Enabled>true</Enabled>\n\
         \x20 </Settings>\n\
         \x20 <Actions Context=\"Author\">\n    <Exec>\n      <Command>{program}</Command>\n      <Arguments>{arguments}</Arguments>\n    </Exec>\n  </Actions>\n\
         </Task>\n",
        description = xml(&item.description),
        remove = xml(&item.remove_with),
        program = xml(&console_host.display().to_string()),
        arguments = xml(&arguments.join(" ")),
    )
}

/// Windows' console host, which starts a console program with no window when
/// it is given `--headless`.
pub fn console_host(system_root: Option<&str>) -> PathBuf {
    let root = system_root.filter(|root| !root.is_empty()).unwrap_or("C:\\Windows");
    PathBuf::from(format!("{}\\System32\\conhost.exe", root.trim_end_matches('\\')))
}

/// Text as UTF-16 with its byte order mark, as `schtasks /XML` reads it.
fn utf16_with_mark(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend(unit.to_le_bytes());
    }
    bytes
}

/// Entries from files named `<prefix>...<ending>` in `folder`.
fn read_named(folder: &Path, ending: &str, parse: impl Fn(&str) -> Option<Entry>) -> Result<Vec<Entry>> {
    let Ok(listing) = std::fs::read_dir(folder) else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for item in listing.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if !(name.starts_with(LABEL_PREFIX) && name.ends_with(ending)) {
            continue;
        }
        if let Some(entry) = std::fs::read_to_string(item.path()).ok().as_deref().and_then(&parse) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

fn run(program: &str, arguments: &[&str]) -> Result<()> {
    run_for(program, arguments, "no scheduled pull was changed")
}

/// Run a system tool. `unchanged` ends the refusal: what was left as it was.
fn run_for(program: &str, arguments: &[&str], unchanged: &str) -> Result<()> {
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|_| Error::refused(format!("{program} could not be run, so {unchanged}")))?;
    if !output.status.success() {
        return Err(Error::refused(format!(
            "{program} refused the change (exit status {}), so {unchanged}",
            output.status.code().unwrap_or(-1)
        )));
    }
    Ok(())
}

fn user_id() -> Result<String> {
    let output = Command::new("id").arg("-u").output().map_err(|_| Error::refused("the user ID is not known"))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unxml(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

/// The launchd agent for an entry.
pub fn launchd_plist(entry: &Entry, program: &Path, log: &Path) -> String {
    let mut arguments = format!("    <string>{}</string>\n", xml(&program.display().to_string()));
    for argument in entry.arguments() {
        arguments.push_str(&format!("    <string>{}</string>\n", xml(&argument)));
    }
    let folder = Path::new(&entry.database).parent().map(|parent| parent.display().to_string()).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \x20 <key>Label</key>\n  <string>{label}</string>\n\
         \x20 <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n\
         \x20 <key>WorkingDirectory</key>\n  <string>{folder}</string>\n\
         \x20 <key>StartInterval</key>\n  <integer>{seconds}</integer>\n\
         \x20 <key>RunAtLoad</key>\n  <false/>\n\
         \x20 <key>StandardOutPath</key>\n  <string>{log}</string>\n\
         \x20 <key>StandardErrorPath</key>\n  <string>{log}</string>\n\
         </dict>\n</plist>\n",
        label = xml(&entry.label),
        folder = xml(&folder),
        seconds = entry.every_hours * 3600,
        log = xml(&log.display().to_string()),
    )
}

fn parse_plist(text: &str) -> Option<Entry> {
    let label = text.split("<key>Label</key>").nth(1)?.split("<string>").nth(1)?.split("</string>").next()?;
    let array = text.split("<key>ProgramArguments</key>").nth(1)?.split("</array>").next()?;
    let strings: Vec<String> =
        array.split("<string>").skip(1).filter_map(|part| part.split("</string>").next()).map(unxml).collect();
    let provider = strings.get(2)?.clone();
    let database = strings.iter().position(|word| word == "--file").and_then(|at| strings.get(at + 1))?.clone();
    let seconds: u32 = text
        .split("<key>StartInterval</key>")
        .nth(1)
        .and_then(|rest| rest.split("<integer>").nth(1))
        .and_then(|rest| rest.split("</integer>").next())
        .and_then(|number| number.trim().parse().ok())
        .unwrap_or(EVERY_HOURS * 3600);
    Some(Entry { label: unxml(label), provider, database, every_hours: seconds / 3600 })
}

/// A systemd word in double quotes.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%"))
}

/// The systemd user service and timer for an entry.
pub fn systemd_units(entry: &Entry, program: &Path) -> (String, String) {
    let mut command = quoted(&program.display().to_string());
    for argument in entry.arguments() {
        command.push(' ');
        command.push_str(&quoted(&argument));
    }
    let service = format!(
        "# Added by ath sync on {provider}. Remove it with ath sync off {provider}.\n\
         [Unit]\nDescription=Athletic Standard: pull {provider}\n\n\
         [Service]\nType=oneshot\nExecStart={command}\n",
        provider = entry.provider,
    );
    let timer = format!(
        "# Added by ath sync on {provider}. Remove it with ath sync off {provider}.\n\
         [Unit]\nDescription=Athletic Standard: pull {provider} every {hours} hours\n\n\
         [Timer]\nOnBootSec=15min\nOnUnitActiveSec={hours}h\nPersistent=true\n\n\
         [Install]\nWantedBy=timers.target\n",
        provider = entry.provider,
        hours = entry.every_hours,
    );
    (service, timer)
}

/// The words of one systemd command line, with their quotes removed.
fn unquote_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(character) = chars.next() {
        match character {
            '"' => quoted = !quoted,
            '\\' if quoted => current.extend(chars.next()),
            ' ' if !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words.into_iter().map(|word| word.replace("%%", "%")).collect()
}

fn parse_service(text: &str) -> Option<Entry> {
    let line = text.lines().find_map(|line| line.strip_prefix("ExecStart="))?;
    let words = unquote_words(line);
    let provider = words.get(2)?.clone();
    let database = words.iter().position(|word| word == "--file").and_then(|at| words.get(at + 1))?.clone();
    let mut entry = Entry::new(&provider, Path::new(&database));
    entry.database = database;
    Some(entry)
}

/// The `schtasks` words that add an entry.
pub fn schtasks_create(entry: &Entry, program: &Path) -> Vec<String> {
    let mut command = format!("\"{}\"", program.display());
    for argument in entry.arguments() {
        command.push(' ');
        if argument.contains(' ') {
            command.push_str(&format!("\"{argument}\""));
        } else {
            command.push_str(&argument);
        }
    }
    vec![
        "/Create".into(),
        "/SC".into(),
        "HOURLY".into(),
        "/MO".into(),
        entry.every_hours.to_string(),
        "/TN".into(),
        format!("{TASK_FOLDER}\\{}", entry.label),
        "/TR".into(),
        command,
        "/F".into(),
    ]
}

/// Entries in the Task Scheduler folder, with each task's command read back.
fn list_tasks() -> Result<Vec<Entry>> {
    let Ok(output) = Command::new("schtasks").args(["/Query", "/FO", "CSV", "/NH"]).output() else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let name = line.split(',').next().unwrap_or_default().trim_matches('"');
        let Some(label) = name.strip_prefix(&format!("\\{TASK_FOLDER}\\")) else {
            continue;
        };
        if !label.starts_with(LABEL_PREFIX) {
            continue;
        }
        let provider = label.trim_start_matches(LABEL_PREFIX).split('.').next().unwrap_or_default().to_string();
        let database = Command::new("schtasks")
            .args(["/Query", "/TN", &format!("{TASK_FOLDER}\\{label}"), "/XML"])
            .output()
            .ok()
            .and_then(|xml| {
                let text = String::from_utf8_lossy(&xml.stdout).into_owned();
                let arguments = unxml(text.split("<Arguments>").nth(1)?.split("</Arguments>").next()?);
                let after = arguments.split("--file ").nth(1)?.trim().trim_matches('"').to_string();
                Some(after)
            })
            .unwrap_or_default();
        entries.push(Entry { label: label.to_string(), provider, database, every_hours: EVERY_HOURS });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry::new("polar", Path::new("/Users/someone/My Records/athlete.ath.sqlite"))
    }

    #[test]
    fn a_launchd_agent_reads_back_as_its_entry() {
        let entry = entry();
        assert!(entry.label.starts_with("org.athleticstandard.sync.polar."));
        let plist = launchd_plist(&entry, Path::new("/usr/local/bin/ath"), Path::new("/tmp/log"));
        assert!(plist.contains("<integer>21600</integer>"));
        assert!(plist.contains("<string>--yes</string>"));
        assert_eq!(parse_plist(&plist), Some(entry));
    }

    #[test]
    fn a_systemd_service_reads_back_as_its_entry() {
        let entry = entry();
        let (service, timer) = systemd_units(&entry, Path::new("/home/someone/.local/bin/ath"));
        assert!(service.contains("ExecStart=\"/home/someone/.local/bin/ath\" \"pull\" \"polar\" \"--yes\" \"--file\""));
        assert!(timer.contains("OnUnitActiveSec=6h"));
        assert_eq!(parse_service(&service), Some(entry));
    }

    #[test]
    fn a_task_names_its_folder_and_quotes_a_path_with_spaces() {
        let words = schtasks_create(&entry(), Path::new("C:\\Program Files\\ath\\ath.exe"));
        assert_eq!(words[0..5], ["/Create", "/SC", "HOURLY", "/MO", "6"]);
        assert!(words[6].starts_with("AthleticStandard\\org.athleticstandard.sync.polar."));
        assert!(words[8]
            .starts_with("\"C:\\Program Files\\ath\\ath.exe\" pull polar --yes --file \"/Users/someone/My Records/"));
    }

    fn login_item() -> LoginItem {
        LoginItem {
            label: "org.athleticstandard.mcp-link".into(),
            arguments: vec!["mcp".into(), "link".into(), "--run".into()],
            description: "keep this computer linked to a hosted connector".into(),
            remove_with: "ath mcp unlink".into(),
            environment: vec![("XDG_CONFIG_HOME".into(), "/home/someone/My Settings".into())],
        }
    }

    #[test]
    fn a_login_item_starts_at_login_and_again_only_after_a_failure() {
        let item = login_item();
        let plist = launchd_login_plist(&item, Path::new("/usr/local/bin/ath"), Path::new("/tmp/link.log"));
        assert!(plist.contains("<key>RunAtLoad</key>\n  <true/>"), "{plist}");
        assert!(plist.contains("<key>SuccessfulExit</key>\n    <false/>"), "{plist}");
        assert!(plist.contains("<string>--run</string>"), "{plist}");
        assert!(plist.contains("<key>XDG_CONFIG_HOME</key>\n    <string>/home/someone/My Settings</string>"));
        assert!(!plist.contains("StartInterval"), "a login item is not a timer");
        // A login item never reads back as a scheduled pull.
        assert_eq!(parse_plist(&plist), None);

        let unit = systemd_login_unit(&item, Path::new("/home/someone/.local/bin/ath"));
        assert!(unit.contains("ExecStart=\"/home/someone/.local/bin/ath\" \"mcp\" \"link\" \"--run\""), "{unit}");
        assert!(unit.contains("Restart=on-failure") && unit.contains("WantedBy=default.target"), "{unit}");
        assert!(unit.contains("Environment=\"XDG_CONFIG_HOME=/home/someone/My Settings\""), "{unit}");
        assert!(unit.starts_with("# Added by Athletic Standard. Remove it with ath mcp unlink."), "{unit}");

        let host = console_host(Some("C:\\WINDOWS\\"));
        assert_eq!(host, PathBuf::from("C:\\WINDOWS\\System32\\conhost.exe"));
        assert_eq!(console_host(None), PathBuf::from("C:\\Windows\\System32\\conhost.exe"));
        let task = task_xml(&item, Path::new("C:\\Program Files\\ath\\ath.exe"), Some("PC\\someone"), &host);
        assert!(task.contains("<LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>PC\\someone</UserId>"));
        assert!(task.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"), "no time limit stops it");
        assert!(task.contains("<RestartOnFailure>"), "{task}");
        // The console host starts the program with no window, so no window
        // opens at login and none must stay open.
        assert!(task.contains("<Command>C:\\WINDOWS\\System32\\conhost.exe</Command>"), "{task}");
        assert!(
            task.contains(
                "<Arguments>--headless &quot;C:\\Program Files\\ath\\ath.exe&quot; mcp link --run</Arguments>"
            ),
            "{task}"
        );
        let bytes = utf16_with_mark("<a>");
        assert_eq!(bytes, [0xFF, 0xFE, b'<', 0, b'a', 0, b'>', 0]);
    }

    #[test]
    fn a_test_folder_holds_a_login_item_as_a_file_apart_from_the_pulls() {
        let folder = std::env::temp_dir().join(format!("ath-scheduler-{}", uuid::Uuid::new_v4().simple()));
        let scheduler = Scheduler::Folder(folder.clone());
        let item = login_item();
        assert!(!scheduler.has_login_item(&item.label));
        scheduler.add_login_item(&item, Path::new("/bin/ath")).unwrap();
        assert!(scheduler.has_login_item(&item.label));
        // Adding it again replaces it.
        scheduler.add_login_item(&item, Path::new("/usr/bin/ath")).unwrap();
        let text = std::fs::read_to_string(folder.join(format!("{}.json", item.label))).unwrap();
        assert!(text.contains("/usr/bin/ath"), "{text}");
        assert!(scheduler.list().unwrap().is_empty(), "a login item is not a scheduled pull");
        // Stopping keeps the item; starting and restarting run it again.
        let read = || -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(folder.join(format!("{}.json", item.label))).unwrap())
                .unwrap()
        };
        scheduler.stop_login_item(&item.label).unwrap();
        assert!(scheduler.has_login_item(&item.label));
        assert_eq!(read()["running"], false);
        scheduler.start_login_item(&item.label).unwrap();
        assert_eq!((read()["running"].clone(), read()["starts"].clone()), (true.into(), 2.into()));
        scheduler.restart_login_item(&item.label).unwrap();
        assert_eq!((read()["running"].clone(), read()["starts"].clone()), (true.into(), 3.into()));
        scheduler.remove_login_item(&item.label).unwrap();
        scheduler.stop_login_item(&item.label).unwrap();
        assert!(!scheduler.has_login_item(&item.label));
        scheduler.remove_login_item(&item.label).unwrap();
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_test_folder_holds_entries_as_files() {
        let folder = std::env::temp_dir().join(format!("ath-scheduler-{}", uuid::Uuid::new_v4().simple()));
        let scheduler = Scheduler::Folder(folder.clone());
        scheduler.install(&entry(), Path::new("/bin/ath")).unwrap();
        assert_eq!(scheduler.list().unwrap(), [entry()]);
        scheduler.remove(&entry()).unwrap();
        assert!(scheduler.list().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }
}
