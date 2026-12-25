//! Scheduled pulls through the computer's own scheduler (D356).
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
        self.read_entries(false)
    }

    /// A confirmation can list affected jobs only if every entry is readable.
    pub fn checked_entries(&self) -> Result<Vec<Entry>> {
        self.read_entries(true)
    }

    fn read_entries(&self, strict: bool) -> Result<Vec<Entry>> {
        let mut entries = match self {
            Scheduler::Folder(folder) => read_named(folder, ".json", strict, |text| {
                serde_json::from_str::<serde_json::Value>(text)
                    .ok()
                    .and_then(|value| serde_json::from_value(value["entry"].clone()).ok())
            })?,
            Scheduler::Launchd { agents, .. } => read_named(agents, ".plist", strict, parse_plist)?,
            Scheduler::Systemd { units } => read_named(units, ".service", strict, parse_service)?,
            Scheduler::TaskScheduler => list_tasks()?,
        };
        entries.sort_by(|left, right| (&left.provider, &left.database).cmp(&(&right.provider, &right.database)));
        Ok(entries)
    }
}

/// Entries from files named `<prefix>...<ending>` in `folder`.
fn read_named(folder: &Path, ending: &str, strict: bool, parse: impl Fn(&str) -> Option<Entry>) -> Result<Vec<Entry>> {
    let listing = match std::fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(error) if strict && error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        Err(_) => return Ok(Vec::new()),
    };
    let mut entries = Vec::new();
    for item in listing {
        let item = match item {
            Ok(item) => item,
            Err(error) if strict => return Err(error.into()),
            Err(_) => continue,
        };
        let name = item.file_name().to_string_lossy().into_owned();
        if !(name.starts_with(LABEL_PREFIX) && name.ends_with(ending)) {
            continue;
        }
        if let Some(entry) = std::fs::read_to_string(item.path()).ok().as_deref().and_then(&parse) {
            entries.push(entry);
        } else if strict {
            return Err(Error::refused("A scheduled entry could not be read. Check it before changing schedules."));
        }
    }
    Ok(entries)
}

fn run(program: &str, arguments: &[&str]) -> Result<()> {
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|_| Error::refused(format!("{program} could not be run, so no scheduled pull was changed")))?;
    if !output.status.success() {
        return Err(Error::refused(format!(
            "{program} refused the change (exit status {}), so no scheduled pull was changed",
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
