//! The `ath` executable: run the command line and exit with its status.
//!
//! `ath __client` alone starts one JavaScript client protocol worker instead
//! (see `athleticstandard::protocol`). The command line never calls it.
//! `ath mcp serve` starts the MCP connector, which owns standard input and
//! output (see `athleticstandard::mcp`). `ath mcp link --run` keeps a linked
//! computer's WebSocket open to its host (see `athleticstandard::mcp::relay`).

fn main() {
    let words: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if athleticstandard::protocol::selects_worker(&words) {
        std::process::exit(athleticstandard::protocol::serve());
    }
    if athleticstandard::mcp::selects_server(&words) {
        std::process::exit(athleticstandard::mcp::serve_main(&words));
    }
    if athleticstandard::mcp::selects_link_runner(&words) {
        std::process::exit(athleticstandard::mcp::relay::run_main());
    }
    std::process::exit(athleticstandard::cli::main());
}
