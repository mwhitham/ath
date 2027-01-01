//! The MCP connector: every `ath` command as a tool an AI app can call (D376,
//! D377). `build-history/v3.3.0/spec.md` Part B describes it.
//!
//! - [`catalog`] lists one tool for each command in the command table.
//! - [`run`] runs a tool's command in this process and keeps what it printed.
//! - [`handler`] answers a tool call wherever the record is: access, preview,
//!   typed confirmation, and the result.
//! - [`local`] runs a call on this computer.
//! - [`access`] and [`settings`] keep and apply what each app may see.
//! - [`server`] is the MCP server `ath mcp serve` runs.
//! - [`views`] are the pages an AI app that shows MCP Apps draws beside the
//!   results of `records_list`, `series`, and `recordings`.
//! - [`commands`] are the `ath mcp` commands a person runs, and [`install`]
//!   sets the connector up in AI apps, which [`apps`] describes.
//! - [`page`] is a page on this computer for choices made in the browser, and
//!   [`person`] asks for secrets and sign-ins through such pages and links.
//! - [`link`] holds the messages between a hosted connector and a linked
//!   computer, [`computer`] is `ath mcp link` and `ath mcp unlink`, and
//!   [`relay`] is the process that keeps the link open.

pub mod access;
pub mod apps;
pub mod catalog;
pub mod commands;
pub mod computer;
pub mod confirm;
pub mod files;
pub mod handler;
pub mod install;
pub mod link;
pub mod local;
pub mod page;
pub mod pages;
pub mod person;
pub mod relay;
pub mod run;
pub mod server;
pub mod settings;
pub mod views;

use std::ffi::OsString;

use crate::cli::parse::{self, Parsed};

/// True when the words start the connector, `ath mcp serve`. It runs as its own
/// process loop, because MCP messages own standard output (spec section 12.2).
pub fn selects_server(words: &[OsString]) -> bool {
    words.len() >= 2 && words[0] == "mcp" && words[1] == "serve"
}

/// True when the words start the process a login item runs for a linked
/// computer, `ath mcp link --run` (spec section 15.2). The words must be exactly
/// these, so `--run` stays out of help and out of every other command.
pub fn selects_link_runner(words: &[OsString]) -> bool {
    words.len() == 3 && words[0] == "mcp" && words[1] == "link" && words[2] == relay::RUN
}

/// Run `ath mcp serve` with these words. Help and mistakes in the words are
/// printed by the command line as usual.
pub fn serve_main(words: &[OsString]) -> i32 {
    let argv: Vec<String> = words.iter().map(|word| word.to_string_lossy().into_owned()).collect();
    let Parsed::Run(args) = parse::parse(&argv) else {
        return crate::cli::main();
    };
    if args.path != ["mcp", "serve"] {
        return crate::cli::main();
    }
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(error) => {
            eprintln!("ath: {error}");
            return 1;
        }
    };
    let file =
        args.value("file").filter(|file| !file.is_empty()).map(|file| crate::cli::runtime::resolve_path(&cwd, file));
    let app = args.value("app").filter(|app| !app.is_empty()).map(str::to_string);
    let env = std::env::vars_os()
        .map(|(key, value)| (key.to_string_lossy().into_owned(), value.to_string_lossy().into_owned()))
        .collect();
    match server::serve(file, cwd, app, env) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("ath: {error}");
            1
        }
    }
}
