//! One handler per command.
//!
//! A handler reads its parsed [`Args`], calls the library, and renders the
//! result through the [`Context`]. It returns a [`Failure`] instead of
//! printing an error, so a refusal is printed once (quirk S4 is not kept).
//!
//! Commands whose library operations are still being built route to
//! [`not_connected`]. Connecting one means adding its handler to
//! [`handler`] and its path to [`CONNECTED`].

mod connect;
mod edit;
mod host;
mod init;
mod model;
mod package;
mod read;
mod routes;
mod setup;
mod shared;
mod write;

pub(crate) use host::sign_in_with;
pub use host::{open_system_browser, HOST_TOKEN_VARIABLE};
pub use package::render_package_preview;
pub use write::render_provider_preview;

use super::parse::Args;
use super::runtime::{CommandResult, Context, Failure};

/// The signature every command handler has.
pub type Handler = fn(&mut Context<'_>, &Args) -> CommandResult;

/// The handler for a command path, such as `["records", "show"]`.
pub fn handler(path: &[&str]) -> Handler {
    match path {
        [] => root,
        ["init"] => init::run,
        ["skill"] => setup::skill_status,
        ["skill", "install"] => setup::skill_install,
        ["migrate"] => setup::migrate,
        ["repair"] => setup::repair,
        ["key"] => model::key_status,
        ["key", "set"] => model::key_set,
        ["key", "clear"] => model::key_clear,
        ["models"] => model::models,
        ["import"] => write::import,
        ["conflicts", "show"] => package::conflicts_show,
        ["conflicts", "resolve"] => package::conflicts_resolve,
        ["export"] => package::export,
        ["host", "connect"] => host::connect,
        ["host", "sign-in"] => host::sign_in_again,
        ["host", "sync"] => host::sync,
        ["host", "status"] => host::status,
        ["host", "resolve"] => host::resolve,
        ["host", "disconnect"] => host::disconnect,
        ["host", "test-kit"] => host::test_kit,
        ["erase"] => package::erase,
        ["connect", "list"] => connect::list,
        ["connect", "status"] => connect::status,
        ["connect", _] => connect::connect,
        ["disconnect"] => connect::disconnect,
        ["pull"] => connect::pull,
        ["sync", "on"] => connect::sync_on,
        ["sync", "off"] => connect::sync_off,
        ["sync", "status"] => connect::sync_status,
        ["log"] => write::log,
        ["link"] => edit::link,
        ["correct"] => edit::correct,
        ["delete"] => edit::delete,
        ["check"] => read::check,
        ["stats"] => read::stats,
        ["records", "list"] => read::records_list,
        ["records", "show"] => read::records_show,
        ["series"] => read::series,
        ["recordings"] => read::recordings,
        ["lookup"] => read::lookup,
        ["calculate"] => read::calculate,
        ["apply"] => read::apply,
        ["predict"] => model::predict,
        ["backtest"] => model::backtest,
        ["share"] => model::share,
        ["grade"] => write::grade,
        ["mcp", "install"] => crate::mcp::install::install,
        ["mcp", "status"] => crate::mcp::install::status,
        ["mcp", "access"] => crate::mcp::commands::access,
        ["mcp", "remove"] => crate::mcp::install::remove,
        ["mcp", "serve"] => mcp_serve,
        ["mcp", "link"] => crate::mcp::computer::link,
        ["mcp", "unlink"] => crate::mcp::computer::unlink,
        _ => not_connected,
    }
}

/// Command paths whose handlers are connected to the native library. An
/// Apple Health export is refused by the import library until its reader is
/// added.
pub const CONNECTED: &[&[&str]] = &[
    &[],
    &["init"],
    &["skill"],
    &["skill", "install"],
    &["migrate"],
    &["repair"],
    &["key"],
    &["key", "set"],
    &["key", "clear"],
    &["models"],
    &["import"],
    &["conflicts", "show"],
    &["conflicts", "resolve"],
    &["export"],
    &["host", "connect"],
    &["host", "sign-in"],
    &["host", "sync"],
    &["host", "status"],
    &["host", "resolve"],
    &["host", "disconnect"],
    &["host", "test-kit"],
    &["erase"],
    &["connect", "garmin"],
    &["connect", "polar"],
    &["connect", "whoop"],
    &["connect", "withings"],
    &["connect", "ultrahuman"],
    &["connect", "google"],
    &["connect", "list"],
    &["connect", "status"],
    &["disconnect"],
    &["pull"],
    &["sync", "on"],
    &["sync", "off"],
    &["sync", "status"],
    &["log"],
    &["link"],
    &["correct"],
    &["delete"],
    &["check"],
    &["stats"],
    &["records", "list"],
    &["records", "show"],
    &["series"],
    &["recordings"],
    &["lookup"],
    &["calculate"],
    &["apply"],
    &["predict"],
    &["backtest"],
    &["share"],
    &["grade"],
    &["mcp", "install"],
    &["mcp", "status"],
    &["mcp", "access"],
    &["mcp", "remove"],
    &["mcp", "serve"],
    &["mcp", "link"],
    &["mcp", "unlink"],
];

/// A command whose library operation is not connected to this executable
/// yet. It reads and writes nothing.
pub fn not_connected(_: &mut Context<'_>, args: &Args) -> CommandResult {
    let name = if args.path.is_empty() { "ath".to_string() } else { format!("ath {}", args.path.join(" ")) };
    Err(Failure::NotConnected(format!(
        "{name} is not connected to the native library yet; nothing was read or written"
    )))
}

/// `ath mcp serve` runs as its own process, started before the command line
/// (see `crate::mcp::selects_server`), because MCP messages own standard
/// output. Run in any other way, it refuses.
fn mcp_serve(_: &mut Context<'_>, _: &Args) -> CommandResult {
    Err(Failure::Refused(
        "ath mcp serve talks to an AI app over standard input and output, and the app starts it; run ath mcp install to set it up"
            .into(),
    ))
}

/// Bare `ath` prints a short guide (section 2). `--update` asks the update
/// service how this ath was installed and what to do.
fn root(context: &mut Context<'_>, args: &Args) -> CommandResult {
    if args.flag("update") {
        return setup::self_update(context);
    }
    let guide = super::help::bare_guide(&context.io.cwd);
    context.say(&guide)
}
