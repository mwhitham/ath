//! The 2.1.0 command inventory and the later changes to the commands it
//! lists, for `tests/cli_inventory.rs` and `tests/cli_executable.rs`.
//!
//! Help text is checked by its shape, not its words (D368): the usage line,
//! the argument names, the option flags, and the subcommand names must be the
//! 2.1.0 ones plus the changes recorded in each later `cli-changes.md`. The
//! words are checked in full through the generated
//! `skills/athletic-standard/references/cli.md` (`tests/generated.rs`).
//! Every probe that prints no help keeps its 2.1.0 output, byte for byte.
#![allow(dead_code)]

use std::path::Path;

use serde_json::Value;

/// The version the 2.1.0 inventory prints.
pub const OLD_VERSION: &str = "2.1.0";

/// The 2.1.0 inventory names the version only where `--version` prints it, so
/// the new text has the software version (D366).
pub const NEW_VERSION: &str = athleticstandard::model::package::SOFTWARE_VERSION;

pub fn inventory() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("build-history/v2.1.1/appendix/command-inventory.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// What a help text promises, without its words: the usage line, the
/// argument names, the option flags, and the subcommand names. Options and
/// subcommands are sorted, because the help groups may change their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    pub usage: String,
    pub arguments: Vec<String>,
    pub options: Vec<String>,
    pub commands: Vec<String>,
}

/// Read the shape of a help text as `src/cli/help.rs` lays it out: the usage
/// line, the description, then the sections. A section starts at a heading, a
/// line that is not indented and ends with a colon. Each item starts two
/// spaces in, and its term ends at the first two spaces. Reading stops at
/// `Examples:`, or at any other line after the sections that is not indented.
pub fn shape(help: &str) -> Shape {
    let mut lines = help.lines();
    let usage = lines.next().unwrap_or_default().to_string();
    let mut shape = Shape { usage, arguments: Vec::new(), options: Vec::new(), commands: Vec::new() };
    let mut section: Option<&str> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            section = match line {
                "Examples:" => break,
                heading if heading.ends_with(':') => Some(heading),
                // The description, before the first section.
                _ if section.is_none() => continue,
                _ => break,
            };
            continue;
        }
        let Some(item) = line.strip_prefix("  ").filter(|item| !item.starts_with(' ')) else {
            continue;
        };
        let term = item.split("  ").next().unwrap_or_default().to_string();
        match section {
            Some("Arguments:") => shape.arguments.push(term),
            Some("Options:") => shape.options.push(term),
            Some(_) => shape.commands.push(term.split(' ').next().unwrap_or_default().to_string()),
            None => {}
        }
    }
    shape.options.sort();
    shape.commands.sort();
    shape
}

/// One change to the command surface after 2.1.0, and where it is recorded.
struct Change {
    /// The command, such as `pull`. The root is `""`.
    path: &'static str,
    /// The new usage after the command path, such as `[options] [provider]`.
    usage: Option<&'static str>,
    /// The new argument names.
    arguments: Option<&'static [&'static str]>,
    /// Options added after 2.1.0.
    added_options: &'static [&'static str],
    /// Subcommands added after 2.1.0.
    added_commands: &'static [&'static str],
}

/// Every change to the 2.1.0 usage lines, arguments, options, and commands.
const CHANGES: &[Change] = &[
    // build-history/v2.1.2/appendix/cli-changes.md, change 1.
    Change {
        path: "skill install",
        usage: Some("[options] [name...]"),
        arguments: Some(&["name"]),
        added_options: &[],
        added_commands: &[],
    },
    // build-history/v3.0.0/appendix/cli-changes.md, change 1.
    Change {
        path: "log",
        usage: None,
        arguments: None,
        added_options: &["--answer <question>=<answer>", "--assume <question>=<answer>"],
        added_commands: &[],
    },
    // build-history/v3.0.0/appendix/cli-changes.md, change 7.
    Change {
        path: "apply",
        usage: None,
        arguments: None,
        added_options: &["--set <name>=<value>", "--save", "-y, --yes"],
        added_commands: &[],
    },
    // build-history/v3.0.0/appendix/cli-changes.md, changes 4, 8, and 9.
    Change {
        path: "",
        usage: None,
        arguments: None,
        added_options: &[],
        added_commands: &["recordings", "lookup", "host"],
    },
    // build-history/v3.2.0/appendix/cli-changes.md, change 1.
    Change {
        path: "export",
        usage: None,
        arguments: None,
        added_options: &["--share <access file>"],
        added_commands: &[],
    },
    // build-history/v3.2.0/appendix/cli-changes.md, change 5.
    Change {
        path: "pull",
        usage: Some("[options] [provider]"),
        arguments: Some(&["provider"]),
        added_options: &["--all", "--from <day>", "--to <day>", "-y, --yes"],
        added_commands: &[],
    },
    Change {
        path: "",
        usage: None,
        arguments: None,
        added_options: &[],
        added_commands: &["connect", "disconnect", "sync"],
    },
    // build-history/v3.3.0/appendix/cli-changes.md, change 1.
    Change { path: "", usage: None, arguments: None, added_options: &[], added_commands: &["mcp"] },
    // build-history/v3.3.0/appendix/cli-changes.md, change 8.
    Change { path: "predict", usage: None, arguments: None, added_options: &["--agent <name>"], added_commands: &[] },
    // build-history/v3.3.0/appendix/cli-changes.md, change 13.
    Change { path: "link", usage: None, arguments: None, added_options: &["--agent <name>"], added_commands: &[] },
    Change { path: "delete", usage: None, arguments: None, added_options: &["--agent <name>"], added_commands: &[] },
    // build-history/v3.3.0/appendix/cli-changes.md, change 10.
    Change {
        path: "erase",
        usage: None,
        arguments: None,
        added_options: &["--expect-erasure <code>"],
        added_commands: &[],
    },
    Change {
        path: "repair",
        usage: None,
        arguments: None,
        added_options: &["--expect-revision-align <code>"],
        added_commands: &[],
    },
    // build-history/v3.3.0/appendix/cli-changes.md, change 14.
    Change { path: "records list", usage: None, arguments: None, added_options: &["--newest"], added_commands: &[] },
];

fn flags(options: &Value) -> Vec<String> {
    options.as_array().unwrap().iter().map(|option| option["flags"].as_str().unwrap().to_string()).collect()
}

/// The shape the 2.1.0 inventory gives a command, with every later change
/// applied when `changes` is given. `entry` is the root program or one
/// command of the inventory.
fn expected(path: &str, entry: &Value, options: &Value, commands: Vec<String>, changes: &[Change]) -> Shape {
    let mut usage = entry["usage"].as_str().unwrap().to_string();
    let mut arguments: Vec<String> = entry
        .get("arguments")
        .and_then(Value::as_array)
        .map(|arguments| arguments.iter().map(|argument| argument["name"].as_str().unwrap().to_string()).collect())
        .unwrap_or_default();
    let mut options = flags(options);
    options.push(entry["help_option"]["flags"].as_str().unwrap().to_string());
    let mut commands = commands;
    if !entry["implicit_help_command"].is_null() {
        commands.push("help".to_string());
    }
    for change in changes.iter().filter(|change| change.path == path) {
        if let Some(new_usage) = change.usage {
            usage = new_usage.to_string();
        }
        if let Some(new_arguments) = change.arguments {
            arguments = new_arguments.iter().map(ToString::to_string).collect();
        }
        options.extend(change.added_options.iter().map(ToString::to_string));
        commands.extend(change.added_commands.iter().map(ToString::to_string));
    }
    let words = if path.is_empty() { "ath".to_string() } else { format!("ath {path}") };
    options.sort();
    commands.sort();
    Shape { usage: format!("Usage: {words} {usage}"), arguments, options, commands }
}

/// The root and every command of the 2.1.0 inventory, each with the shape
/// its help must have now.
pub fn expected_shapes() -> Vec<(Vec<String>, Shape)> {
    shapes(CHANGES)
}

/// The root and every command of the 2.1.0 inventory, each with its 2.1.0
/// help text and the shape the inventory's own fields give it. The shape
/// reader must read each text as those fields say.
pub fn shapes_in_2_1_0() -> Vec<(Vec<String>, Shape, String)> {
    let inventory = inventory();
    let mut texts = vec![inventory["program"]["help_text"].as_str().unwrap().to_string()];
    texts.extend(
        inventory["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|command| command["help_text"].as_str().unwrap().to_string()),
    );
    shapes(&[]).into_iter().zip(texts).map(|((path, shape), text)| (path, shape, text)).collect()
}

fn shapes(changes: &[Change]) -> Vec<(Vec<String>, Shape)> {
    let inventory = inventory();
    let program = &inventory["program"];
    let root_commands =
        program["subcommands"].as_array().unwrap().iter().map(|name| name.as_str().unwrap().to_string());
    let mut cases =
        vec![(Vec::new(), expected("", program, &program["global_options"], root_commands.collect(), changes))];
    for command in inventory["commands"].as_array().unwrap() {
        let path = command["path"].as_str().unwrap();
        let commands = command["subcommands"].as_array().unwrap().iter().map(|name| name.as_str().unwrap().to_string());
        cases.push((
            path.split(' ').map(ToString::to_string).collect(),
            expected(path, command, &command["options"], commands.collect(), changes),
        ));
    }
    assert_eq!(cases.len(), 33, "the root and 32 commands");
    cases
}

/// The command whose help a probe prints, such as `["conflicts", "show"]`
/// for `ath conflicts help show`, when its expected output is help.
pub fn help_path(argv: &[String], stdout: &str, stderr: &str) -> Option<Vec<String>> {
    if !stdout.starts_with("Usage: ") && !stderr.starts_with("Usage: ") {
        return None;
    }
    Some(argv.iter().filter(|word| !matches!(word.as_str(), "help" | "--help" | "-h")).cloned().collect())
}

/// One probe's 2.1.0 result: exit status, standard output, standard error.
pub type Run = (i32, String, String);

/// Compare a probe's result with its 2.1.0 result. A probe that prints help
/// is compared by shape, and its help must be what `<path> --help` prints
/// now (`help_now`). Every other probe matches byte for byte, with the new
/// version, apart from the one probe 3.2.0 changed.
pub fn check_probe(
    argv: &[String],
    expected: &Run,
    got: &Run,
    help_now: &dyn Fn(&[String]) -> String,
) -> Result<(), String> {
    let (status, stdout, stderr) = got;
    if argv == ["pull", "garmin"] {
        // build-history/v3.2.0/appendix/cli-changes.md, change 5: `--date`
        // is optional, so the pull looks for the database instead of
        // refusing the missing option.
        if *status != 1 || !stderr.contains("no athlete.ath.sqlite in") {
            return Err(format!("{argv:?}: got {status} {stdout:?} {stderr:?}"));
        }
        return Ok(());
    }
    let expected_stdout = expected.1.replace(OLD_VERSION, NEW_VERSION);
    let expected_stderr = expected.2.replace(OLD_VERSION, NEW_VERSION);
    let Some(path) = help_path(argv, &expected_stdout, &expected_stderr) else {
        if (status, stdout, stderr) != (&expected.0, &expected_stdout, &expected_stderr) {
            return Err(format!(
                "{argv:?}: expected {} {expected_stdout:?} {expected_stderr:?}, got {status} {stdout:?} {stderr:?}",
                expected.0
            ));
        }
        return Ok(());
    };
    // D368: help is checked by its shape. The help goes to the same stream
    // as in 2.1.0, and the other stream stays as it was.
    let (help, other, expected_other) = if expected_stdout.starts_with("Usage: ") {
        (stdout, stderr, &expected_stderr)
    } else {
        (stderr, stdout, &expected_stdout)
    };
    let shape_now = expected_shapes()
        .into_iter()
        .find(|(command, _)| *command == path)
        .map(|(_, shape)| shape)
        .expect("every probe that prints help names a command of the inventory");
    if *status != expected.0 || other != expected_other || shape(help) != shape_now || *help != help_now(&path) {
        return Err(format!(
            "{argv:?}: expected status {} and the help of {path:?}, got {status}:\n{stdout}\n{stderr}",
            expected.0
        ));
    }
    Ok(())
}
