//! The command line matches the 2.1.0 inventory: every command's help text,
//! byte for byte, and every parse-only probe's stdout, stderr, and exit
//! status. The expected differences are the version and the changes listed in
//! the 2.1.1, 2.1.2, and 3.0.0 `cli-changes.md` appendices.

use std::collections::BTreeMap;
use std::path::Path;

use athleticstandard::cli::{self, Io, Services, Terminal};
use serde_json::Value;

const OLD_VERSION: &str = "2.1.0";
/// The 2.1.0 inventory names the version only where `--version` prints it, so
/// the new text has the software version (D366).
const NEW_VERSION: &str = athleticstandard::model::package::SOFTWARE_VERSION;

/// The 2.1.0 `migrate` help said the backup needed a `sqlite3` program. The
/// native backup uses SQLite's own interface, so the sentence is gone
/// (`build-history/v2.1.1/appendix/cli-changes.md`, change 6).
const SQLITE3_SENTENCE: &str = "\n\nRequires the `sqlite3` command-line tool on PATH for verified backups (same as\n`ath repair` when repair candidates exist).";

/// 3.0.0 adds `ath recordings` to the root help, after `ath series`,
/// `ath lookup` after `ath records`, and `ath host` after `ath export`
/// (`build-history/v3.0.0/appendix/cli-changes.md`, changes 4, 8, and 9).
fn with_3_0_0_commands(text: &str) -> String {
    const SERIES: &str = "  series [options] <quantity>                 read a sample series back: one row per day, or the raw samples\n";
    const RECORDINGS: &str = "  recordings [options] [recording]            read a device recording's readings, or one quantity across recordings in a time range\n";
    const RECORDS: &str = "  records                                     find stable record IDs, inspect one record, and read its revision history\n";
    const LOOKUP: &str = "  lookup [options] <reference>                look up a reference to a record: available, changed since, deleted, erased, not found, or another database\n";
    const EXPORT: &str =
        "  export [options] <directory>                write a complete deterministic Athletic Standard JSON package\n";
    const HOST: &str = "  host                                        keep a local copy of a record on a host, and work on it offline\n";
    let text = text
        .replace(SERIES, &format!("{SERIES}{RECORDINGS}"))
        .replace(RECORDS, &format!("{RECORDS}{LOOKUP}"))
        .replace(EXPORT, &format!("{EXPORT}{HOST}"));
    with_3_2_0_commands(&text)
}

/// 3.2.0 adds `ath connect` and `ath disconnect` before `ath pull`, and
/// `ath sync` after it, and `ath pull` reads every connected provider
/// (`build-history/v3.2.0/appendix/cli-changes.md`, change 5).
fn with_3_2_0_commands(text: &str) -> String {
    const PULL_2_1_0: &str =
        "  pull [options] <source>                     read one day from Garmin's personal connection\n";
    const CONNECTIONS: &str = "  connect                                     sign in to a provider with your own developer app or key, or list who syncs\n  disconnect [options] <provider>             cancel a provider login at the provider, then delete it here; your records stay\n  pull [options] [provider]                   get new data from a provider you connected; shows a preview, then writes with --yes\n  sync                                        pull a provider on a schedule with this computer's scheduler; off until you switch it on\n";
    text.replace(PULL_2_1_0, CONNECTIONS)
}

fn inventory() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("build-history/v2.1.1/appendix/command-inventory.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Run `ath` in-process with no terminal, empty input, and an empty folder.
fn run(argv: &[String]) -> (i32, String, String) {
    let folder = tempfile::tempdir().unwrap();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut stdin: &[u8] = b"";
    let mut open_terminal = || None;
    let io = Io {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdin: &mut stdin,
        terminal: Terminal::default(),
        open_terminal: &mut open_terminal,
        cwd: folder.path().to_path_buf(),
        env: BTreeMap::new(),
    };
    let status = cli::run(argv, io, Services::default());
    (status, String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

/// Help texts that 2.1.2 changes on purpose, with the words each must hold.
fn changed_in_2_1_2(path: &[String]) -> Option<&'static [&'static str]> {
    match path.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["skill"] => Some(&[
            "Usage: ath skill [options] [command]",
            "$ ath skill install hyrox",
            "it is installed only when you\nname it",
            "One you edited is kept, and ath skill marks it edited.",
        ]),
        ["skill", "install"] => {
            Some(&["Usage: ath skill install [options] [name...]", "a coaching skill: crossfit or\n"])
        }
        // build-history/v3.0.0/appendix/cli-changes.md, change 1.
        ["log"] => Some(&[
            "Usage: ath log [options] [entry...]",
            "--answer <question>=<answer>",
            "--assume <question>=<answer>",
        ]),
        // build-history/v3.2.0/appendix/cli-changes.md, change 1.
        ["export"] => {
            Some(&["Usage: ath export [options] <directory>", "--exported-at <timestamp>", "--share <access file>"])
        }
        // build-history/v3.2.0/appendix/cli-changes.md, change 5.
        ["pull"] => Some(&[
            "Usage: ath pull [options] [provider]",
            "--all",
            "--from <day>",
            "--to <day>",
            "--date <day>",
            "--base-url <url>",
            "-y, --yes",
        ]),
        // build-history/v3.0.0/appendix/cli-changes.md, change 7.
        ["apply"] => {
            Some(&["Usage: ath apply [options] <calculation>", "--set <name>=<value>", "--save", "--record <id>"])
        }
        _ => None,
    }
}

fn words(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|word| word.as_str().unwrap().to_string()).collect()
}

#[test]
fn every_help_text_matches_the_inventory() {
    let inventory = inventory();
    let mut cases = vec![(Vec::new(), inventory["program"]["help_text"].as_str().unwrap().to_string())];
    for command in inventory["commands"].as_array().unwrap() {
        let path: Vec<String> = command["path"].as_str().unwrap().split(' ').map(ToString::to_string).collect();
        cases.push((path, command["help_text"].as_str().unwrap().to_string()));
    }
    assert_eq!(cases.len(), 33, "the root and 32 commands");
    let mut failures = Vec::new();
    for (path, expected) in cases {
        let mut argv = path.clone();
        argv.push("--help".to_string());
        let (status, stdout, stderr) = run(&argv);
        let expected = with_3_0_0_commands(&expected.replace(OLD_VERSION, NEW_VERSION).replace(SQLITE3_SENTENCE, ""));
        if let Some(required) = changed_in_2_1_2(&path) {
            // build-history/v2.1.2/appendix/cli-changes.md, change 1: the full
            // text is checked by tests/generated.rs through references/cli.md.
            let missing: Vec<&&str> = required.iter().filter(|part| !stdout.contains(**part)).collect();
            if status != 0 || !missing.is_empty() || !stderr.is_empty() {
                failures.push(format!("ath {} --help lacks {missing:?}:\n{stdout}", path.join(" ")));
            }
            continue;
        }
        if status != 0 || stdout != expected || !stderr.is_empty() {
            failures.push(format!(
                "ath {} --help: status {status}, stderr {stderr:?}\n--- expected\n{expected}\n--- got\n{stdout}",
                path.join(" ")
            ));
        }
    }
    assert!(failures.is_empty(), "{} help texts differ:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn every_probe_matches_the_inventory() {
    let inventory = inventory();
    let probes = inventory["probes"].as_array().unwrap();
    assert_eq!(probes.len(), 31);
    let mut failures = Vec::new();
    for probe in probes {
        let argv = words(&probe["argv"]);
        let expected_status = probe["exit_status"].as_i64().unwrap() as i32;
        let expected_stdout = with_3_0_0_commands(&probe["stdout"].as_str().unwrap().replace(OLD_VERSION, NEW_VERSION));
        let expected_stderr = probe["stderr"].as_str().unwrap().replace(OLD_VERSION, NEW_VERSION);
        let (status, stdout, stderr) = run(&argv);
        if argv == ["pull", "garmin"] {
            // 3.2.0 change 5: `--date` is optional, so the pull looks for the
            // database instead of refusing the missing option.
            if status != 1 || !stderr.contains("no athlete.ath.sqlite in") {
                failures.push(format!("{argv:?}: got {status} {stdout:?} {stderr:?}"));
            }
            continue;
        }
        if status != expected_status || stdout != expected_stdout || stderr != expected_stderr {
            failures.push(format!(
                "{argv:?}: expected {expected_status} {expected_stdout:?} {expected_stderr:?}, got {status} {stdout:?} {stderr:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{} probes differ:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn version_is_the_package_version() {
    assert_eq!(run(&["--version".to_string()]), (0, format!("{NEW_VERSION}\n"), String::new()));
    assert_eq!(run(&["-V".to_string()]), (0, format!("{NEW_VERSION}\n"), String::new()));
}

#[test]
fn help_follows_a_terminal_width() {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut stdin: &[u8] = b"";
    let mut open_terminal = || None;
    let io = Io {
        stdout: &mut stdout,
        stderr: &mut stderr,
        stdin: &mut stdin,
        terminal: Terminal { stdout: true, stdout_columns: Some(120), ..Terminal::default() },
        open_terminal: &mut open_terminal,
        cwd: std::env::temp_dir(),
        env: BTreeMap::new(),
    };
    assert_eq!(cli::run(&["init".to_string(), "--help".to_string()], io, Services::default()), 0);
    let text = String::from_utf8(stdout).unwrap();
    assert!(text.contains(
        "  --units <units>      metric | imperial — display only; stored values are always metric (default: \"metric\")\n"
    ));
}
