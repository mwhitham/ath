//! The command definition table.
//!
//! Every command, argument, and option of `ath` is defined once here. The Clap
//! parser and the Commander-style help text are both built from this table, so
//! a flag cannot be described one way in help and parsed another way.
//!
//! The commands, arguments, options, and defaults come from the 2.1.0 program
//! (`build-history/v2.1.1/appendix/command-inventory.json`) and the changes
//! listed in each later `cli-changes.md`. The descriptions and examples are
//! written in plain English for a first-time reader (D368), because the
//! command pages of the docs site are built from them (D365).
//! Option `flags` use Commander's notation: `-y, --yes` is a flag with a short
//! form, `--revision <number>` takes a required value, and `--no-skill` is a
//! negated flag whose value is true unless the flag is given.

/// The help group headings on `ath --help`. They appear in the order of the
/// first command under each, and the docs menu uses the same groups.
pub const GROUP_SET_UP: &str = "Set up:";
pub const GROUP_ADD: &str = "Add your data:";
pub const GROUP_LOOK: &str = "Look at your data:";
pub const GROUP_CALCULATE: &str = "Calculate and predict:";
pub const GROUP_FIX: &str = "Fix your data:";
pub const GROUP_SHARE: &str = "Share and back up:";

/// The description of the built-in `-h, --help` option.
pub const HELP_OPTION_DESCRIPTION: &str = "show this help";

/// The description of the implicit `help [command]` subcommand.
pub const HELP_COMMAND_DESCRIPTION: &str = "show the help for a command";

/// One command or subcommand.
#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// The heading this command is listed under in its parent's help.
    /// `None` lists it under `Commands:`.
    pub group: Option<&'static str>,
    pub arguments: &'static [ArgumentSpec],
    pub options: &'static [OptionSpec],
    pub subcommands: &'static [CommandSpec],
    /// True when the command runs on its own. A command with subcommands and
    /// no action is a group: it prints its help when no subcommand is named,
    /// and it has the implicit `help [command]` subcommand.
    pub action: bool,
    /// Text printed after the generated help, starting with its heading line.
    pub examples: Option<&'static str>,
}

impl CommandSpec {
    /// True for a group command, which has the implicit `help [command]`.
    pub fn has_help_command(&self) -> bool {
        !self.subcommands.is_empty() && !self.action
    }

    pub fn subcommand(&self, name: &str) -> Option<&'static CommandSpec> {
        self.subcommands.iter().find(|command| command.name == name)
    }

    pub fn option(&self, id: &str) -> Option<&'static OptionSpec> {
        self.options.iter().find(|option| option.id == id)
    }

    /// The option a command-line word names exactly, such as `-y` or `--yes`.
    pub fn option_named(&self, word: &str) -> Option<&'static OptionSpec> {
        self.options.iter().find(|option| option.is(word))
    }
}

/// A positional argument.
#[derive(Debug, Clone, Copy)]
pub struct ArgumentSpec {
    pub name: &'static str,
    pub required: bool,
    /// Collects every remaining word. Only the last argument can be variadic.
    pub variadic: bool,
    pub description: &'static str,
}

/// How an option's value is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueParser {
    /// The text as given.
    Text,
    /// A whole number of at least 1, read as JavaScript's `Number()` reads
    /// text. Anything else is refused (S6).
    PositiveInteger,
}

/// An option's default when it is not given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultValue {
    None,
    Text(&'static str),
    Integer(u64),
}

/// The special meaning of an option, beyond carrying a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionKind {
    /// An ordinary option.
    Ordinary,
    /// `-V, --version`: prints the version and exits as soon as it is read.
    Version,
}

/// One option.
#[derive(Debug, Clone, Copy)]
pub struct OptionSpec {
    /// The parsed value's name for handlers: Commander's attribute name in
    /// snake case. `--dry-run` is `dry_run`; `--no-skill` is `skill`.
    pub id: &'static str,
    /// Commander's flag text, shown in help and in error messages.
    pub flags: &'static str,
    pub description: &'static str,
    /// Required on the command line (Commander's `requiredOption`).
    pub mandatory: bool,
    /// Every occurrence is kept in order, starting from an empty list (S7).
    /// Help shows `(default: [])`.
    pub repeatable: bool,
    pub parser: ValueParser,
    pub default: DefaultValue,
    pub kind: OptionKind,
}

const fn option(id: &'static str, flags: &'static str, description: &'static str) -> OptionSpec {
    OptionSpec {
        id,
        flags,
        description,
        mandatory: false,
        repeatable: false,
        parser: ValueParser::Text,
        default: DefaultValue::None,
        kind: OptionKind::Ordinary,
    }
}

/// An option without a value, such as `--json` or `--no-skill`.
const fn flag(id: &'static str, flags: &'static str, description: &'static str) -> OptionSpec {
    option(id, flags, description)
}

/// An option with a required value, such as `--file <path>`.
const fn value(id: &'static str, flags: &'static str, description: &'static str) -> OptionSpec {
    option(id, flags, description)
}

const fn version(id: &'static str, flags: &'static str, description: &'static str) -> OptionSpec {
    OptionSpec { kind: OptionKind::Version, ..option(id, flags, description) }
}

impl OptionSpec {
    const fn mandatory(self) -> Self {
        OptionSpec { mandatory: true, ..self }
    }

    const fn repeatable(self) -> Self {
        OptionSpec { repeatable: true, ..self }
    }

    const fn positive_integer(self) -> Self {
        OptionSpec { parser: ValueParser::PositiveInteger, ..self }
    }

    const fn default_text(self, text: &'static str) -> Self {
        OptionSpec { default: DefaultValue::Text(text), ..self }
    }

    const fn default_integer(self, number: u64) -> Self {
        OptionSpec { default: DefaultValue::Integer(number), ..self }
    }

    /// The flag words, split as Commander splits them: `-y, --yes` gives
    /// `["-y", "--yes"]` and `--revision <number>` gives
    /// `["--revision", "<number>"]`.
    fn words(&self) -> impl Iterator<Item = &'static str> {
        self.flags.split([' ', ',', '|']).filter(|word| !word.is_empty())
    }

    /// The short form, such as `-y`.
    pub fn short(&self) -> Option<&'static str> {
        self.words().find(|word| word.len() == 2 && word.starts_with('-') && !word.starts_with("--"))
    }

    /// The long form, such as `--yes`.
    pub fn long(&self) -> &'static str {
        self.words().find(|word| word.starts_with("--")).expect("every option in the table has a long form")
    }

    /// The value placeholder without brackets, such as `number`, for an
    /// option that takes a value.
    pub fn value_name(&self) -> Option<&'static str> {
        self.words().find(|word| word.starts_with('<')).map(|word| word.trim_start_matches('<').trim_end_matches('>'))
    }

    pub fn takes_value(&self) -> bool {
        self.value_name().is_some()
    }

    /// A `--no-*` flag. Its value is true unless the flag is given.
    pub fn negated(&self) -> bool {
        self.long().starts_with("--no-")
    }

    /// True when `word` is this option's short or long form.
    pub fn is(&self, word: &str) -> bool {
        self.short() == Some(word) || self.long() == word
    }

    /// The default as help prints it: `JSON.stringify` of the default value.
    pub fn default_display(&self) -> Option<String> {
        if self.repeatable {
            return Some("[]".to_string());
        }
        match self.default {
            DefaultValue::None => None,
            DefaultValue::Text(text) => Some(crate::json::to_string(&crate::json::Value::String(text.to_string()))),
            DefaultValue::Integer(number) => Some(number.to_string()),
        }
    }
}

const fn required(name: &'static str, description: &'static str) -> ArgumentSpec {
    ArgumentSpec { name, required: true, variadic: false, description }
}

const fn optional(name: &'static str, description: &'static str) -> ArgumentSpec {
    ArgumentSpec { name, required: false, variadic: false, description }
}

const fn optional_variadic(name: &'static str, description: &'static str) -> ArgumentSpec {
    ArgumentSpec { name, required: false, variadic: true, description }
}

/// The root command, `ath`.
pub static ROOT: CommandSpec = CommandSpec {
    name: "ath",
    description: "Athletic Standard keeps your training and recovery data in one file on your computer, in an open format you and your AI agent can read. It keeps what a device measured apart from what you report yourself.",
    group: None,
    arguments: &[],
    options: &[
        version("version", "-V, --version", "print the version number of ath"),
        flag(
            "update",
            "--update",
            "install the newest ath with the tool you installed it with, such as npm, then update the agent skills in this folder",
        ),
    ],
    // The order sets the help groups and the order within each group.
    subcommands: &[
        INIT, SKILL, KEY, MODELS, MCP, // Set up
        IMPORT, CONNECT, DISCONNECT, PULL, SYNC, LOG, LINK, // Add your data
        STATS, SERIES, RECORDINGS, RECORDS, LOOKUP, CHECK, // Look at your data
        APPLY, CALCULATE, PREDICT, GRADE, BACKTEST, SHARE, // Calculate and predict
        CORRECT, DELETE, ERASE, CONFLICTS, // Fix your data
        EXPORT, HOST, MIGRATE, REPAIR, // Share and back up
    ],
    action: true,
    examples: Some(include_str!("examples/ath.txt")),
};

/// Find a command by its path below the root, such as `["records", "show"]`.
pub fn find(path: &[&str]) -> Option<&'static CommandSpec> {
    let mut command: &'static CommandSpec = &ROOT;
    for name in path {
        command = command.subcommand(name)?;
    }
    Some(command)
}

/// Every command below the root, depth first, with its path.
pub fn all_commands() -> Vec<(Vec<&'static str>, &'static CommandSpec)> {
    fn walk(
        prefix: &[&'static str],
        command: &'static CommandSpec,
        out: &mut Vec<(Vec<&'static str>, &'static CommandSpec)>,
    ) {
        for sub in command.subcommands {
            let mut path = prefix.to_vec();
            path.push(sub.name);
            out.push((path.clone(), sub));
            walk(&path, sub, out);
        }
    }
    let mut out = Vec::new();
    walk(&[], &ROOT, &mut out);
    out
}

pub const INIT: CommandSpec = CommandSpec {
    name: "init",
    description: "create your record, the file athlete.ath.sqlite, in this folder, with well-known benchmark workouts such as Fran already defined",
    group: Some(GROUP_SET_UP),
    arguments: &[],
    options: &[
        value("name", "--name <name>", "your name, so the record says whose it is"),
        value("birth_year", "--birth-year <year>", "your birth year, which some calculations need, such as maximum heart rate by age"),
        value("sex", "--sex <sex>", "your sex, male or female, which some calculations also need"),
        value("units", "--units <units>", "the units for showing values, metric or imperial; your record always stores them in metric units")
            .default_text("metric"),
        value("timezone", "--timezone <name>", "your usual time zone, such as America/Chicago, which decides where each day starts and ends"),
        value("file", "--file <path>", "create the record at this path instead")
            .default_text("athlete.ath.sqlite"),
        flag("yes", "-y, --yes", "skip the questions, and use the options you gave and the defaults"),
        flag("empty", "--empty", "create an empty record, with no profile and no benchmarks, to restore a package from ath export into"),
        flag("skill", "--no-skill", "do not install the agent skill, even when an AI agent's folder is here"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/init.txt")),
};

pub const MCP: CommandSpec = CommandSpec {
    name: "mcp",
    description: "use your record from an AI app, such as Claude Code, Codex, Claude, or ChatGPT, through MCP, the Model Context Protocol that AI apps use to call other programs",
    group: Some(GROUP_SET_UP),
    arguments: &[],
    options: &[],
    subcommands: &[MCP_INSTALL, MCP_STATUS, MCP_ACCESS, MCP_REMOVE, MCP_SERVE, MCP_LINK, MCP_UNLINK],
    action: false,
    examples: Some(include_str!("examples/mcp.txt")),
};

pub const MCP_LINK: CommandSpec = CommandSpec {
    name: "link",
    description: "link this computer to a hosted connector, so Claude, or ChatGPT on the web, can use your record while this computer is on; a login item starts the link each time you log in",
    group: None,
    arguments: &[required(
        "address",
        "the hosted connector's address, such as https://records.example.org/mcp, or the host's own address",
    )],
    options: &[
        value("file", "--file <path>", "the record chat apps use; without it, the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MCP_UNLINK: CommandSpec = CommandSpec {
    name: "unlink",
    description: "end this computer's link to a hosted connector, and remove its sign-in and its login item; your record stays as it is",
    group: None,
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MCP_INSTALL: CommandSpec = CommandSpec {
    name: "install",
    description: "set up the connector in AI apps on this computer, such as Claude Code, and choose their access and record",
    group: None,
    arguments: &[optional_variadic(
        "app",
        "set up only the apps you name: claude-code, codex, claude-desktop, cursor, vscode, gemini, antigravity, devin, or grok",
    )],
    options: &[
        value(
            "file",
            "--file <path>",
            "the record the apps use; without it, you choose, or with --yes the one in this folder",
        ),
        value("access", "--access <level>", "full, read-only, or choose; without it, you are asked"),
        value(
            "share",
            "--share <category>",
            "a kind of data the apps may read, such as completed_workouts, with --access choose",
        )
        .repeatable(),
        flag(
            "changes",
            "--changes",
            "with --access choose, let the apps also add, change, and delete records of those kinds",
        ),
        flag(
            "yes",
            "-y, --yes",
            "ask nothing: set up the apps you name, or every app found here, with --access and the record",
        ),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MCP_STATUS: CommandSpec = CommandSpec {
    name: "status",
    description:
        "show which AI apps have the connector, the record and access each uses, and any link to a hosted connector",
    group: None,
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MCP_REMOVE: CommandSpec = CommandSpec {
    name: "remove",
    description: "take the connector out of AI apps; your record stays as it is",
    group: None,
    arguments: &[optional_variadic("app", "take it out of only the apps you name; without it, every app that has it")],
    options: &[
        flag("yes", "-y, --yes", "do not ask before taking it out of every app that has it"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MCP_ACCESS: CommandSpec = CommandSpec {
    name: "access",
    description:
        "show or change what your AI apps may see and do: full access, read only, or only the kinds of data you choose",
    group: None,
    arguments: &[optional(
        "app",
        "change one app, such as codex; without it, every app you set up. A new name sets up an app you added by hand",
    )],
    options: &[
        value("access", "--access <level>", "full, read-only, or choose; without it, you are asked at a terminal"),
        value(
            "file",
            "--file <path>",
            "for an app you added by hand, the record it uses; without it, the record in this folder",
        ),
        value(
            "share",
            "--share <category>",
            "a kind of data the apps may read, such as completed_workouts, with --access choose",
        )
        .repeatable(),
        flag(
            "changes",
            "--changes",
            "with --access choose, let the apps also add, change, and delete records of those kinds",
        ),
        flag("json", "--json", "print every app's settings as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MCP_SERVE: CommandSpec = CommandSpec {
    name: "serve",
    description: "run the connector for one AI app; the app starts it and talks to it, so you do not run it yourself",
    group: None,
    arguments: &[],
    options: &[
        value(
            "app",
            "--app <name>",
            "the AI app that started the connector, such as codex; each entry it saves names this app as the agent that wrote it",
        ),
        value("file", "--file <path>", "the record the app uses; without it, the one in the folder the app started in"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const SKILL: CommandSpec = CommandSpec {
    name: "skill",
    description: "show where the agent skills are installed here, and whether each copy is up to date; a skill is a folder of instructions an AI agent reads",
    group: Some(GROUP_SET_UP),
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[SKILL_INSTALL],
    action: true,
    examples: Some(include_str!("examples/skill.txt")),
};

pub const SKILL_INSTALL: CommandSpec = CommandSpec {
    name: "install",
    description: "copy the skills into .agents/skills, and into each AI agent's folder here, such as .claude",
    group: None,
    arguments: &[optional_variadic(
        "name",
        "install only the skills you name, such as the coaching skill crossfit or hyrox",
    )],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MIGRATE: CommandSpec = CommandSpec {
    name: "migrate",
    description: "update a record made by an older ath to the layout this version uses; shows a preview, then makes a checked backup before it changes anything",
    group: Some(GROUP_SHARE),
    arguments: &[optional("file", "the record file to update; without it, the one in this folder")],
    options: &[
        value("file", "--file <path>", "update a record file other than the one in this folder"),
        value(
            "confirm_migration",
            "--confirm-migration <database-id>",
            "the record's database ID from the preview, typed exactly, to confirm from a script",
        ),
        flag("yes", "-y, --yes", "make the update the preview shows, after you read it"),
        flag("dry_run", "--dry-run", "show the preview, and change nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never updates the record"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/migrate.txt")),
};

pub const REPAIR: CommandSpec = CommandSpec {
    name: "repair",
    description: "check that what commands read matches each record's saved version, and rebuild it where it does not, such as after some npm 1.0.0 imports",
    group: Some(GROUP_SHARE),
    arguments: &[optional("file", "the record file to repair; without it, the one in this folder")],
    options: &[
        value("file", "--file <path>", "repair a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "make the repair, after you read the preview"),
        flag(
            "from_revision",
            "--from-revision",
            "also rebuild the part that commands read where its values differ from the saved version, such as after a direct edit to the database file",
        ),
        value(
            "confirm_revision_align",
            "--confirm-revision-align <database-id>",
            "the record's database ID from the preview, typed exactly, to confirm --from-revision",
        ),
        value(
            "expect_revision_align",
            "--expect-revision-align <code>",
            "the code of the list of records the person agreed to rebuild, which the MCP connector passes; nothing is repaired when that list has changed",
        ),
        flag("dry_run", "--dry-run", "show how many records would change, and change nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never repairs"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/repair.txt")),
};

pub const IMPORT: CommandSpec = CommandSpec {
    name: "import",
    description: "add data from an Apple Health, WHOOP, Oura, Garmin, or Strava export, or restore a package from ath export; shows a preview, then writes with --yes",
    group: Some(GROUP_ADD),
    arguments: &[required("path", "the export file or folder from a provider, or a package folder that ath export wrote")],
    options: &[
        value(
            "mapping",
            "--mapping <name>",
            "read a JSON file from another app through a mapping file, which says which field is which: a name such as open-wearables, or a path",
        ),
        value("file", "--file <path>", "write into a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "write what the preview shows, when it has no conflicts"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never writes"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/import.txt")),
};

pub const CONFLICTS: CommandSpec = CommandSpec {
    name: "conflicts",
    description: "resolve the conflicts that importing a package found: records that differ between your record and the package in a way ath cannot decide alone",
    group: Some(GROUP_FIX),
    arguments: &[],
    options: &[],
    subcommands: &[CONFLICTS_SHOW, CONFLICTS_RESOLVE],
    action: false,
    examples: Some(include_str!("examples/conflicts.txt")),
};

pub const CONFLICTS_SHOW: CommandSpec = CommandSpec {
    name: "show",
    description: "show both versions of each conflicting record: yours, and the package's",
    group: None,
    arguments: &[optional("record-id", "the ID of one conflicting record to show")],
    options: &[
        value("file", "--file <path>", "read the conflicts of a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const CONFLICTS_RESOLVE: CommandSpec = CommandSpec {
    name: "resolve",
    description: "choose which version to keep for one conflict: yours, the package's, or one you correct",
    group: None,
    arguments: &[required("record-id", "the ID of the conflicting record")],
    options: &[
        value(
            "choice",
            "--choice <choice>",
            "local keeps yours, imported takes the package's, and corrected uses --data",
        )
        .mandatory(),
        value("data", "--data <json>", "all of the corrected record's data, as JSON; needed with --choice corrected"),
        value("file", "--file <path>", "settle the conflicts of a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const HOST: CommandSpec = CommandSpec {
    name: "host",
    description: "keep a copy of your record from a host, work on it offline, and sync the changes; a host is a server that shares a record with a coach or an app",
    group: Some(GROUP_SHARE),
    arguments: &[],
    options: &[],
    subcommands: &[HOST_CONNECT, HOST_SIGN_IN, HOST_SYNC, HOST_STATUS, HOST_RESOLVE, HOST_DISCONNECT, HOST_TEST_KIT],
    action: false,
    examples: Some(include_str!("examples/host.txt")),
};

pub const HOST_CONNECT: CommandSpec = CommandSpec {
    name: "connect",
    description: "sign in to a host in your browser, and download your record from it into a new file here",
    group: None,
    arguments: &[required("url", "the host's address, such as https://records.example.org")],
    options: &[
        value("client_id", "--client-id <id>", "the app ID that the host's sign-in provider gave ath"),
        value("athlete", "--athlete <id>", "which record to download, when you have more than one on the host"),
        value("issuer", "--issuer <url>", "the address of the sign-in provider, when the host does not name one"),
        value("to", "--to <path>", "the file to create; without it, athlete.ath.sqlite in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const HOST_SIGN_IN: CommandSpec = CommandSpec {
    name: "sign-in",
    description:
        "sign in to the host again in your browser, when your saved sign-in has ended or is not on this computer",
    group: None,
    arguments: &[],
    options: &[value("file", "--file <path>", "a record file connected to a host, other than the one in this folder")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const HOST_SYNC: CommandSpec = CommandSpec {
    name: "sync",
    description: "get the changes from the host, then send the changes you made here",
    group: None,
    arguments: &[],
    options: &[
        value("file", "--file <path>", "a record file connected to a host, other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const HOST_STATUS: CommandSpec = CommandSpec {
    name: "status",
    description: "show the host, the changes waiting to be sent, and the records waiting for you to choose a version",
    group: None,
    arguments: &[],
    options: &[
        value("file", "--file <path>", "a record file connected to a host, other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const HOST_RESOLVE: CommandSpec = CommandSpec {
    name: "resolve",
    description: "choose which version to keep of a record that changed both here and on the host",
    group: None,
    arguments: &[required("record-id", "the ID of the record waiting for your choice")],
    options: &[
        value(
            "keep",
            "--keep <host|mine>",
            "host keeps the host's version; mine keeps the host's history and adds your version on top",
        )
        .mandatory(),
        value("file", "--file <path>", "a record file connected to a host, other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const HOST_TEST_KIT: CommandSpec = CommandSpec {
    name: "test-kit",
    description:
        "check that a host lets you download your complete record at any time; ends with exit status 1 when it does not",
    group: None,
    arguments: &[required("url", "the host's address")],
    options: &[
        value("athlete", "--athlete <id>", "which record to check, when you have more than one on the host"),
        value("client_id", "--client-id <id>", "the app ID that the host's sign-in provider gave ath"),
        value("issuer", "--issuer <url>", "the address of the sign-in provider, when the host does not name one"),
        flag(
            "write",
            "--write",
            "also write one note, and check that the next download holds it; use a test record for this",
        ),
        flag("json", "--json", "print the report as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const HOST_DISCONNECT: CommandSpec = CommandSpec {
    name: "disconnect",
    description: "forget the host and your saved sign-in; the copy on this computer stays as it is",
    group: None,
    arguments: &[],
    options: &[
        value("file", "--file <path>", "a record file connected to a host, other than the one in this folder"),
        flag("yes", "-y, --yes", "disconnect even when records are waiting for your choice"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const EXPORT: CommandSpec = CommandSpec {
    name: "export",
    description: "back up your whole record as a package, a new folder of JSON files that other programs can read; --share writes a smaller copy for one person",
    group: Some(GROUP_SHARE),
    arguments: &[required("directory", "the new folder to create for the package; it must not exist yet")],
    options: &[
        value("exported_at", "--exported-at <timestamp>", "write this exact UTC time into the package as the time of the export"),
        value("share", "--share <access file>", "write a shared copy that holds only what this access file allows, for a coach or an app"),
        value("file", "--file <path>", "export a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/export.txt")),
};

pub const LOG: CommandSpec = CommandSpec {
    name: "log",
    description: "add a workout result, a reading, or a note to your record, in your own words or as JSON from an agent",
    group: Some(GROUP_ADD),
    arguments: &[optional_variadic("entry", "what to write, in your own words, with no quotes needed; leave it off to paste it instead, then press Ctrl-D")],
    options: &[
        value("benchmark", "--benchmark <name>", "the name of the workout for a result you type, instead of a name made from the day"),
        value("at", "--at <timestamp>", "when it happened, as an exact UTC time with milliseconds, such as 2026-12-08T18:30:00.000Z; without it, now"),
        value("agent", "--agent <name>", "the name of the AI agent writing the record"),
        value(
            "answer",
            "--answer <question>=<answer>",
            "answer a follow-up question the preview asks; give it once for each answer",
        )
        .repeatable(),
        value(
            "assume",
            "--assume <question>=<answer>",
            "an agent's best guess for a question it may answer for you; allowed only when your athlete profile's follow_up_questions preference is ask_none, which means ask no follow-up questions",
        )
        .repeatable(),
        value(
            "attachment",
            "--attachment <path>",
            "attach a picture or a document: a PNG, JPEG, WebP, or PDF file; give it once for each file",
        )
        .repeatable(),
        value("file", "--file <path>", "write into a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "write it without asking, for scripts or when you are sure"),
        flag("dry_run", "--dry-run", "show what would be written, and write nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never writes"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/log.txt")),
};

pub const LINK: CommandSpec = CommandSpec {
    name: "link",
    description: "connect a benchmark result, such as your Fran time, to the workout session it happened in",
    group: Some(GROUP_ADD),
    arguments: &[
        required("result-id", "the ID of the benchmark result"),
        required("session-id", "the ID of the workout session"),
    ],
    options: &[
        value(
            "revision",
            "--revision <number>",
            "the result's current revision, its version number, as ath records list shows it",
        )
        .mandatory()
        .positive_integer(),
        value("agent", "--agent <name>", "the name of the AI agent making the link"),
        value("file", "--file <path>", "change a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "write it without asking, after you read the preview"),
        flag("dry_run", "--dry-run", "show what would change, and change nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never writes"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/link.txt")),
};

pub const CORRECT: CommandSpec = CommandSpec {
    name: "correct",
    description:
        "change what one record says by replacing all of its data; the earlier version stays in the record's history",
    group: Some(GROUP_FIX),
    arguments: &[required("record-id", "the ID of the record to correct")],
    options: &[
        value(
            "revision",
            "--revision <number>",
            "the record's current revision, its version number, as ath records list shows it",
        )
        .mandatory()
        .positive_integer(),
        value(
            "data",
            "--data <json>",
            "all of the record's new data, as JSON; a field you leave out is not in the new version",
        )
        .mandatory(),
        value("agent", "--agent <name>", "the name of the AI agent making the correction"),
        value(
            "attachment",
            "--attachment <path>",
            "attach a picture or a document: a PNG, JPEG, WebP, or PDF file; give it once for each file",
        )
        .repeatable(),
        value("file", "--file <path>", "change a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "write it without asking, after you read the preview"),
        flag("dry_run", "--dry-run", "show what would change, and change nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never writes"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/correct.txt")),
};

pub const DELETE: CommandSpec = CommandSpec {
    name: "delete",
    description: "hide one record from your current data; ath keeps the record and its whole history",
    group: Some(GROUP_FIX),
    arguments: &[required("record-id", "the ID of the record to hide")],
    options: &[
        value(
            "revision",
            "--revision <number>",
            "the record's current revision, its version number, as ath records list shows it",
        )
        .mandatory()
        .positive_integer(),
        value("agent", "--agent <name>", "the name of the AI agent hiding the record"),
        value("file", "--file <path>", "change a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "hide it without asking, after you read the preview"),
        flag("dry_run", "--dry-run", "show what would change, and change nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never writes"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/delete.txt")),
};

pub const ERASE: CommandSpec = CommandSpec {
    name: "erase",
    description: "remove one record, its history, and every record that depends on it, for good; this cannot be undone",
    group: Some(GROUP_FIX),
    arguments: &[required("record-id", "the ID of the record to erase")],
    options: &[
        value(
            "revision",
            "--revision <number>",
            "the record's current revision, its version number, as ath records list shows it",
        )
        .mandatory()
        .positive_integer(),
        value(
            "reason",
            "--reason <code>",
            "why you erase it: athlete_request, legal_requirement, recorded_in_error, or other",
        )
        .default_text("athlete_request"),
        value(
            "confirm_erasure",
            "--confirm-erasure <record-id>",
            "the second confirmation: the record ID again, typed exactly",
        ),
        value(
            "expect_erasure",
            "--expect-erasure <code>",
            "the code of the list of records and files the person agreed to erase, which the MCP connector passes; nothing is erased when that list has changed",
        ),
        value("file", "--file <path>", "change a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "give the first confirmation, after you read the preview"),
        flag("dry_run", "--dry-run", "show everything that would be erased, and erase nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never erases"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/erase.txt")),
};

pub const CHECK: CommandSpec = CommandSpec {
    name: "check",
    description: "check that your record still follows every rule of the Athletic Standard format",
    group: Some(GROUP_LOOK),
    arguments: &[optional("file", "the record file to check; without it, the one in this folder")],
    options: &[
        value("file", "--file <path>", "check a record file other than the one in this folder"),
        flag(
            "validate_export",
            "--validate-export",
            "also write a complete package to a temporary folder, check it, then delete it",
        ),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/check.txt")),
};

pub const KEY: CommandSpec = CommandSpec {
    name: "key",
    description: "save or show your keys: an AI gateway key to call a model, or your Garmin Personal API key; keys stay in your password store, never in your record",
    group: Some(GROUP_SET_UP),
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[KEY_SET, KEY_CLEAR],
    action: true,
    examples: Some(include_str!("examples/key.txt")),
};

pub const KEY_SET: CommandSpec = CommandSpec {
    name: "set",
    description: "save a key in your computer's password store: a Vercel or OpenRouter gateway key, or your Garmin Personal API key",
    group: None,
    arguments: &[required("gateway", "vercel or openrouter for an AI gateway key, or garmin for your Garmin Personal API key")],
    options: &[],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const KEY_CLEAR: CommandSpec = CommandSpec {
    name: "clear",
    description: "delete a saved AI gateway key from your computer's password store",
    group: None,
    arguments: &[optional("gateway", "vercel or openrouter; without it, both are deleted")],
    options: &[],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const MODELS: CommandSpec = CommandSpec {
    name: "models",
    description:
        "list the AI models your gateway offers that can reason through a prediction, or save the one ath predict uses",
    group: Some(GROUP_SET_UP),
    arguments: &[],
    options: &[
        value(
            "default",
            "--default <name>",
            "save this model as your usual one, in the file athlete.ath.model next to your record",
        ),
        value(
            "gateway",
            "--gateway <name>",
            "the AI gateway to ask, vercel or openrouter, when you saved keys for both",
        ),
        value(
            "file",
            "--file <path>",
            "the record file whose usual model to save, when it is not the one in this folder",
        ),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/models.txt")),
};

pub const PREDICT: CommandSpec = CommandSpec {
    name: "predict",
    description: "predict your next result on a benchmark, a named workout such as Fran; --json prints the evidence for your AI agent instead",
    group: Some(GROUP_CALCULATE),
    arguments: &[required("benchmark", "the benchmark to predict, such as fran; ath stats lists them all")],
    options: &[
        value("model", "--model <name>", "the AI model to use this time; ath models lists them"),
        value("gateway", "--gateway <name>", "the AI gateway to use, vercel or openrouter, when you saved keys for both"),
        value("as_of", "--as-of <time>", "predict as of an earlier day, such as 2026-01-31, or an exact UTC time; ath hides everything after it"),
        value("timezone", "--timezone <name>", "the time zone for an --as-of day, such as America/Chicago"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
        value("agent", "--agent <name>", "the name of the AI agent asking for the prediction; without it, ath-terminal"),
        flag("yes", "-y, --yes", "save the prediction without asking"),
        flag("dry_run", "--dry-run", "show the prediction, and save nothing"),
        flag("json", "--json", "print the evidence as JSON for your AI agent to predict from; no model or key is needed"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/predict.txt")),
};

pub const BACKTEST: CommandSpec = CommandSpec {
    name: "backtest",
    description: "test AI models on your past results, each predicting results you already have; writes a report file and leaves your record as it is",
    group: Some(GROUP_CALCULATE),
    arguments: &[],
    options: &[
        value("model", "-m, --model <name>", "an AI model to test; give it more than once to compare models").repeatable(),
        flag("all", "--all", "test every model that ath models lists, after showing how many there are"),
        value("gateway", "--gateway <name>", "the AI gateway to use, vercel or openrouter, when you saved keys for both"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "do not ask before a long run with --all"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/backtest.txt")),
};

pub const SHARE: CommandSpec = CommandSpec {
    name: "share",
    description: "not built yet; for now, it shows where your newest backtest report is",
    group: Some(GROUP_CALCULATE),
    arguments: &[],
    options: &[
        value("file", "--file <path>", "look beside a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/share.txt")),
};

pub const GRADE: CommandSpec = CommandSpec {
    name: "grade",
    description:
        "score a saved prediction against a benchmark result you logged; a result inside the predicted range is a hit",
    group: Some(GROUP_CALCULATE),
    arguments: &[required("prediction-id", "the ID of the prediction")],
    options: &[
        value("result", "--result <record-id>", "the ID of the benchmark result to grade it against").mandatory(),
        value("calculation_version", "--calculation-version <version>", "the version of the grading method")
            .default_text("prediction-grade-v1"),
        value("file", "--file <path>", "write into a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "save the grade without asking, after you read the preview"),
        flag("dry_run", "--dry-run", "show what would be written, and write nothing"),
        flag("json", "--json", "print the preview as JSON, for an agent or a script; it never writes"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/grade.txt")),
};

pub const APPLY: CommandSpec = CommandSpec {
    name: "apply",
    description: "run one calculation skill, such as heart-rate-zones, on your data; a calculation skill is an installed file that describes one calculation",
    group: Some(GROUP_CALCULATE),
    arguments: &[required("calculation", "the name of the calculation skill, such as heart-rate-zones")],
    options: &[
        value(
            "record",
            "--record <id>",
            "the ID of the one record to calculate from; a threshold calculation, such as critical-power, reads many workouts and takes none",
        ),
        value(
            "set",
            "--set <name>=<value>",
            "a setting for a threshold calculation, such as sport=cycling; give it once for each setting",
        )
        .repeatable(),
        flag("save", "--save", "show the result record this would save; add --yes to save it"),
        flag("yes", "-y, --yes", "with --save: save the result in your record"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/apply.txt")),
};

pub const CONNECT: CommandSpec = CommandSpec {
    name: "connect",
    description: "connect to a provider, such as Polar or WHOOP, with your own developer app or key, so ath pull can read your data; or list the providers",
    group: Some(GROUP_ADD),
    arguments: &[],
    options: &[],
    subcommands: &[
        CONNECT_GARMIN,
        CONNECT_POLAR,
        CONNECT_WHOOP,
        CONNECT_WITHINGS,
        CONNECT_ULTRAHUMAN,
        CONNECT_GOOGLE,
        CONNECT_LIST,
        CONNECT_STATUS,
    ],
    action: false,
    examples: Some(include_str!("examples/connect.txt")),
};

/// The options of `ath connect <provider>` for a provider that signs in
/// with OAuth.
const OAUTH_CONNECT_OPTIONS: &[OptionSpec] = &[
    value("client_id", "--client-id <id>", "the client ID of the developer app you registered with the provider"),
    value(
        "redirect_uri",
        "--redirect-uri <url>",
        "the HTTPS address you registered with your app, for a provider that does not accept an address on this computer",
    ),
    flag("json", "--json", "print the result as JSON, for an agent or a script"),
];

const fn connect_provider(name: &'static str, description: &'static str) -> CommandSpec {
    CommandSpec {
        name,
        description,
        group: None,
        arguments: &[],
        options: OAUTH_CONNECT_OPTIONS,
        subcommands: &[],
        action: true,
        examples: None,
    }
}

pub const CONNECT_GARMIN: CommandSpec = CommandSpec {
    name: "garmin",
    description: "save your own Garmin Personal API key, after checking that it works",
    group: None,
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const CONNECT_POLAR: CommandSpec = connect_provider(
    "polar",
    "sign in to Polar AccessLink, Polar's data service, with your own app's client ID and secret",
);
pub const CONNECT_WHOOP: CommandSpec =
    connect_provider("whoop", "sign in to WHOOP with your own app's client ID and secret");
pub const CONNECT_WITHINGS: CommandSpec = connect_provider(
    "withings",
    "sign in to Withings with your own app's client ID and secret, then paste back the address the browser ends on",
);
pub const CONNECT_ULTRAHUMAN: CommandSpec =
    connect_provider("ultrahuman", "sign in to Ultrahuman with your own app's client ID and secret");
pub const CONNECT_GOOGLE: CommandSpec = connect_provider(
    "google",
    "sign in to the Google Health API with the client ID and secret of your own Google Cloud project",
);

pub const CONNECT_LIST: CommandSpec = CommandSpec {
    name: "list",
    description: "show each provider: whether ath can read from it, how, and what you need; and if not, why, and whose decision it was",
    group: None,
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const CONNECT_STATUS: CommandSpec = CommandSpec {
    name: "status",
    description: "show each provider you connected and its scheduled pulls; it never prints a key or a secret",
    group: None,
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const DISCONNECT: CommandSpec = CommandSpec {
    name: "disconnect",
    description: "cancel your login at a provider, delete it from this computer, and stop its scheduled pulls; the data you already pulled stays",
    group: Some(GROUP_ADD),
    arguments: &[required("provider", "the provider to disconnect: garmin, polar, whoop, withings, ultrahuman, or google")],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const PULL: CommandSpec = CommandSpec {
    name: "pull",
    description: "get new data from a provider you connected; shows a preview, then writes with --yes",
    group: Some(GROUP_ADD),
    arguments: &[optional(
        "provider",
        "the provider to read from: garmin, polar, whoop, withings, ultrahuman, or google",
    )],
    options: &[
        flag("all", "--all", "read from every provider you connected"),
        value(
            "from",
            "--from <day>",
            "the first day to read, such as 2026-01-31; without it, 3 days before your newest record from this provider",
        ),
        value("to", "--to <day>", "the last day to read, such as 2026-01-31; without it, today"),
        value(
            "date",
            "--date <day>",
            "Garmin only: read one day the way version 2.1.0 did, and write it at once, with no preview",
        ),
        value("base_url", "--base-url <url>", "with --date: the Garmin address to read from, for a test server"),
        value("file", "--file <path>", "write into a record other than the one in this folder"),
        flag("yes", "-y, --yes", "write what the preview shows"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/pull.txt")),
};

pub const SYNC: CommandSpec = CommandSpec {
    name: "sync",
    description: "pull new data from a provider every 6 hours, through this computer's scheduler; it stays off until you switch it on",
    group: Some(GROUP_ADD),
    arguments: &[],
    options: &[],
    subcommands: &[SYNC_ON, SYNC_OFF, SYNC_STATUS],
    action: false,
    examples: Some(include_str!("examples/sync.txt")),
};

pub const SYNC_ON: CommandSpec = CommandSpec {
    name: "on",
    description: "after you confirm, pull new data from a provider into this record every 6 hours",
    group: None,
    arguments: &[required(
        "provider",
        "the provider to pull from: garmin, polar, whoop, withings, ultrahuman, or google",
    )],
    options: &[
        value("file", "--file <path>", "pull into a record file other than the one in this folder"),
        flag("yes", "-y, --yes", "switch it on without asking, once you have read what it does"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const SYNC_OFF: CommandSpec = CommandSpec {
    name: "off",
    description: "remove every scheduled pull of a provider from this computer",
    group: None,
    arguments: &[required("provider", "the provider to stop: garmin, polar, whoop, withings, ultrahuman, or google")],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const SYNC_STATUS: CommandSpec = CommandSpec {
    name: "status",
    description: "list every scheduled pull on this computer, with the command that switches each one off",
    group: None,
    arguments: &[],
    options: &[flag("json", "--json", "print the result as JSON, for an agent or a script")],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const CALCULATE: CommandSpec = CommandSpec {
    name: "calculate",
    description: "run a built-in calculation on your readings, such as a baseline or a trend; it changes nothing in your record",
    group: Some(GROUP_CALCULATE),
    arguments: &[
        required("operation", "the calculation to run: summary, baseline, trend, coverage, compare-sources, correlation, workout-drift, or provider-period-summary"),
        required("quantity", "what to calculate on: a measured quantity such as hrv_rmssd, a provider score such as recovery, or a summary type"),
    ],
    options: &[
        value("record_kind", "--record-kind <kind>", "the kind of data to read: measurement, provider-score, provider-summary, or session-summary").default_text("measurement"),
        value("period_type", "--period-type <type>", "the provider's own period, such as oura_day_unspecified; needed for provider-period-summary"),
        value("source", "--source <id>", "use one source only: the device or app the readings came from; ath stats lists the source IDs"),
        value("compare_source", "--compare-source <id>", "the second source, for compare-sources or correlation"),
        value("other_quantity", "--other-quantity <quantity>", "the second quantity, for correlation"),
        value("session", "--session <record-id>", "the ID of the workout session, for workout-drift"),
        value("from", "--from <time>", "the first day to read, such as 2026-01-31, or an exact UTC time"),
        value("to", "--to <time>", "the last day to read, such as 2026-01-31, or an exact UTC time"),
        value("timezone", "--timezone <name>", "the time zone that decides where each day starts, such as America/Chicago; without it, the one in your athlete profile"),
        value("group", "--group <period>", "how to group the results: none, day, week, or month").default_text("none"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, with every record it read, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/calculate.txt")),
};

pub const SERIES: CommandSpec = CommandSpec {
    name: "series",
    description: "show the readings a device takes many times a day, such as heart rate: one row per day, or every reading with --raw",
    group: Some(GROUP_LOOK),
    arguments: &[required("quantity", "the kind of reading, one of: heart_rate, hrv_beats, ecg_beats, hrv_sdnn, respiratory_rate, oxygen_saturation, steps, active_energy, distance_walking_running, distance_cycling, distance_swimming, running_speed, running_power, running_stride_length, running_vertical_oscillation, running_ground_contact_time, physical_effort, basal_energy, exercise_time, flights_climbed, walking_speed, walking_step_length, walking_asymmetry_percentage, time_in_daylight")],
    options: &[
        value("from", "--from <time>", "the first day to read, such as 2026-01-31, or an exact UTC time"),
        value("to", "--to <time>", "the last day to read, such as 2026-01-31, or an exact UTC time"),
        value("source", "--source <id>", "readings from one source only, the device or app they came from, when two measured the same thing; ath stats lists the IDs"),
        value("timezone", "--timezone <name>", "the time zone that decides where each day starts, such as America/Chicago; without it, the one in your athlete profile"),
        value("limit", "--limit <count>", "the most readings to read").positive_integer().default_integer(10000),
        flag("raw", "--raw", "show every reading, not one row per day"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/series.txt")),
};

pub const RECORDINGS: CommandSpec = CommandSpec {
    name: "recordings",
    description: "show the readings of a device recording, such as heart rate every second of a ride, or one kind of reading across recordings",
    group: Some(GROUP_LOOK),
    arguments: &[optional("recording", "the ID of a device recording; ath records list --type device_recording lists them")],
    options: &[
        value("quantity", "--quantity <quantity>", "the kind of reading to read across recordings: heart_rate, power, cadence, speed, distance, altitude, temperature, or position; needed without a recording ID"),
        value("from", "--from <time>", "the first day to read, such as 2026-01-31, or an exact UTC time"),
        value("to", "--to <time>", "the last day to read, such as 2026-01-31, or an exact UTC time"),
        value("timezone", "--timezone <name>", "the time zone that decides where each day starts, such as America/Chicago; without it, the one in your athlete profile"),
        value("revision", "--revision <number>", "read an earlier version of the recording, by its revision number").positive_integer(),
        value("limit", "--limit <count>", "the most readings to read").positive_integer().default_integer(100000),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/recordings.txt")),
};

pub const LOOKUP: CommandSpec = CommandSpec {
    name: "lookup",
    description: "check where a reference to a record leads: available, changed since, deleted, erased, not found, or another database",
    group: Some(GROUP_LOOK),
    arguments: &[required("reference", "a reference such as athleticstandard:<database_id>/<record_id>@<revision>, or the ID of a record in this file, with @<revision> if you want one")],
    options: &[
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/lookup.txt")),
};

pub const STATS: CommandSpec = CommandSpec {
    name: "stats",
    description: "show what your record holds: how many records of each type, the days they cover, where they came from, and your baselines",
    group: Some(GROUP_LOOK),
    arguments: &[optional("file", "the record file to summarize; without it, the one in this folder")],
    options: &[
        value("file", "--file <path>", "summarize a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: Some(include_str!("examples/stats.txt")),
};

pub const RECORDS: CommandSpec = CommandSpec {
    name: "records",
    description: "list your records and their IDs, or show one record and every earlier version of it",
    group: Some(GROUP_LOOK),
    arguments: &[],
    options: &[],
    subcommands: &[RECORDS_LIST, RECORDS_SHOW],
    action: false,
    examples: Some(include_str!("examples/records.txt")),
};

pub const RECORDS_LIST: CommandSpec = CommandSpec {
    name: "list",
    description: "list the current records with their IDs, in the order they were saved",
    group: None,
    arguments: &[],
    options: &[
        value("type", "--type <record-type>", "show only one record type, such as workout_session"),
        flag("include_deleted", "--include-deleted", "also show records hidden with ath delete"),
        value("limit", "--limit <count>", "the most records to show").positive_integer().default_integer(100),
        flag(
            "newest",
            "--newest",
            "list the most recently saved records first, by when each was added, not when it happened",
        ),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};

pub const RECORDS_SHOW: CommandSpec = CommandSpec {
    name: "show",
    description: "show one record, an earlier version of it, its history, or the records it links to",
    group: None,
    arguments: &[required("record-id", "the ID of the record, from ath records list")],
    options: &[
        value("revision", "--revision <number>", "show this earlier version, by its revision number")
            .positive_integer(),
        flag("history", "--history", "also list every version of the record"),
        flag("links", "--links", "also list the records it links to, and the records that link to it"),
        value("file", "--file <path>", "use a record file other than the one in this folder"),
        flag("json", "--json", "print the result as JSON, for an agent or a script"),
    ],
    subcommands: &[],
    action: true,
    examples: None,
};
