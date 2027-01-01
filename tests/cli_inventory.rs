//! The command line matches the 2.1.0 inventory. Every command's help has the
//! 2.1.0 usage line, argument names, option flags, and subcommands, plus the
//! changes listed in the 2.1.1, 2.1.2, 3.0.0, 3.2.0, and 3.3.0 `cli-changes.md`
//! appendices. Its words are plain English since 3.2.1, and the generated
//! `references/cli.md` checks them in full (D368). Every parse-only probe
//! keeps its stdout, stderr, and exit status.

#[path = "inventory_support/mod.rs"]
mod inventory_support;

use std::collections::BTreeMap;

use athleticstandard::cli::{self, Io, Services, Terminal};
use inventory_support::{check_probe, expected_shapes, inventory, shape, shapes_in_2_1_0, NEW_VERSION};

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

fn words(value: &serde_json::Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|word| word.as_str().unwrap().to_string()).collect()
}

#[test]
fn every_help_text_has_the_inventory_shape() {
    let mut failures = Vec::new();
    for (path, expected) in expected_shapes() {
        let mut argv = path.clone();
        argv.push("--help".to_string());
        let (status, stdout, stderr) = run(&argv);
        let got = shape(&stdout);
        if status != 0 || !stderr.is_empty() || got != expected {
            failures.push(format!(
                "ath {} --help: status {status}, stderr {stderr:?}\n--- expected\n{expected:#?}\n--- got\n{got:#?}",
                path.join(" ")
            ));
        }
    }
    assert!(failures.is_empty(), "{} help texts differ:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn the_shape_reader_reads_each_2_1_0_help_text_as_the_inventory_fields_say() {
    for (path, expected, text) in shapes_in_2_1_0() {
        assert_eq!(shape(&text), expected, "ath {}", path.join(" "));
    }
}

#[test]
fn every_probe_matches_the_inventory() {
    let inventory = inventory();
    let probes = inventory["probes"].as_array().unwrap();
    assert_eq!(probes.len(), 31);
    let help_now = |path: &[String]| {
        let mut argv = path.to_vec();
        argv.push("--help".to_string());
        run(&argv).1
    };
    let mut failures = Vec::new();
    for probe in probes {
        let argv = words(&probe["argv"]);
        let expected = (
            probe["exit_status"].as_i64().unwrap() as i32,
            probe["stdout"].as_str().unwrap().to_string(),
            probe["stderr"].as_str().unwrap().to_string(),
        );
        if let Err(failure) = check_probe(&argv, &expected, &run(&argv), &help_now) {
            failures.push(failure);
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
    // At 80 columns this description wraps after "such as".
    assert!(text.contains(
        "  --birth-year <year>  your birth year, which some calculations need, such as maximum heart rate by age\n"
    ));
}
