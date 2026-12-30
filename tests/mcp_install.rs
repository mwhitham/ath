//! `ath mcp install`, `status`, and `remove` (spec Part B, section 14). Each test
//! runs in a new home folder, with the apps' settings folders made by hand and
//! stand-in programs on `PATH`, and checks the files the apps read afterwards.

mod common;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use athleticstandard::cli::runtime::VERSION;
use athleticstandard::mcp::install::{native_target, PAGE_VARIABLE};
use common::Session;
use serde_json::Value;

/// A home folder, a training folder with a record, and the environment both
/// give a command.
struct Computer {
    _home: common::Folder,
    _training: common::Folder,
    home: PathBuf,
    training: PathBuf,
    bin: PathBuf,
}

impl Computer {
    fn new() -> Computer {
        let home = common::private_folder();
        let training = common::private_folder();
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo-athlete/athlete.ath.sqlite");
        std::fs::copy(demo, training.path().join("athlete.ath.sqlite")).unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        Computer {
            home: home.path().to_path_buf(),
            training: training.path().to_path_buf(),
            bin,
            _home: home,
            _training: training,
        }
    }

    fn env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        let home = self.home.display().to_string();
        env.insert("HOME".to_string(), home.clone());
        env.insert("USERPROFILE".to_string(), home);
        env.insert("APPDATA".to_string(), self.home.join("AppData").display().to_string());
        // Only the stand-ins: an app installed on the computer running the tests
        // must not count as found.
        env.insert("PATH".to_string(), self.bin.display().to_string());
        for name in ["SystemRoot", "TEMP", "TMP"] {
            if let Ok(value) = std::env::var(name) {
                env.insert(name.to_string(), value);
            }
        }
        env
    }

    fn session(&self) -> Session {
        Session { env: self.env(), ..Session::piped(&self.training) }
    }

    fn terminal(&self, answers: &str) -> Session {
        Session { env: self.env(), ..Session::terminal(&self.training, answers) }
    }

    /// Make an app's settings folder, so the app counts as found.
    fn has(&self, folder: &str) -> PathBuf {
        let path = self.home.join(folder);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn record(&self) -> PathBuf {
        self.training.join("athlete.ath.sqlite")
    }

    fn settings(&self) -> Value {
        let folder = athleticstandard::mcp::settings::folder(&self.env()).unwrap();
        match std::fs::read_to_string(folder.join("mcp.json")) {
            Ok(text) => serde_json::from_str(&text).unwrap(),
            Err(_) => Value::Null,
        }
    }

    /// A stand-in program on `PATH`, written as a shell script.
    #[cfg(unix)]
    fn program(&self, name: &str, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = self.bin.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// The program an in-process command registers: this test's own.
fn this_program() -> String {
    athleticstandard::files::simplified(std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap())
        .display()
        .to_string()
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|error| panic!("{error}: {text}"))
}

fn codex_toml(computer: &Computer) -> String {
    std::fs::read_to_string(computer.home.join(".codex/config.toml")).unwrap()
}

/// The program an app's entry named `ath` starts, read as the app reads it.
fn command_of(computer: &Computer, app: &str) -> String {
    let app = athleticstandard::mcp::apps::find(app).unwrap();
    match athleticstandard::mcp::apps::read(app, &computer.env()).unwrap() {
        athleticstandard::mcp::apps::Found::Entry(entry) => entry.command,
        other => panic!("{} has no entry: {other:?}", app.id),
    }
}

fn results(report: &Value) -> Vec<(String, String)> {
    report["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|app| (app["app"].as_str().unwrap().to_string(), app["result"].as_str().unwrap().to_string()))
        .collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(app, result)| (app.to_string(), result.to_string())).collect()
}

#[test]
fn an_install_with_yes_sets_up_the_apps_found_and_keeps_their_other_entries() {
    let computer = Computer::new();
    computer.has(".codex");
    let cursor = computer.has(".cursor").join("mcp.json");
    std::fs::write(&cursor, "{\"mcpServers\":{\"notes\":{\"type\":\"stdio\",\"command\":\"notes\"}}}\n").unwrap();
    let out = computer.session().run(&["mcp", "install", "--access", "read-only", "--yes", "--json"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let report = json(&out.stdout);
    assert_eq!(results(&report), pairs(&[("codex", "added"), ("cursor", "added")]), "only the apps found");
    assert_eq!(report["record"], computer.record().display().to_string());
    assert_eq!(report["access"], serde_json::json!({ "level": "read-only" }));

    let toml = codex_toml(&computer);
    assert_eq!(command_of(&computer, "codex"), this_program());
    assert!(toml.contains("args = [\"mcp\", \"serve\", \"--app\", \"codex\"]"), "{toml}");
    assert!(toml.contains("tool_timeout_sec = 600"), "{toml}");
    let cursor = json(&std::fs::read_to_string(&cursor).unwrap());
    assert_eq!(cursor["mcpServers"]["notes"]["command"], "notes", "another entry is kept");
    assert_eq!(cursor["mcpServers"]["ath"]["type"], "stdio");
    assert_eq!(cursor["mcpServers"]["ath"]["args"], serde_json::json!(["mcp", "serve", "--app", "cursor"]));

    let settings = computer.settings();
    assert_eq!(settings["apps"]["codex"]["record"], computer.record().display().to_string());
    assert_eq!(settings["apps"]["cursor"]["access"]["level"], "read-only");

    // A second install of one app updates its entry and its access only.
    let again = computer.session().run(&["mcp", "install", "codex", "--access", "full", "--yes"]);
    assert_eq!(again.status, 0, "{}", again.stderr);
    assert!(again.stdout.contains("Codex: updated"), "{}", again.stdout);
    assert!(again.stdout.contains("with full access"), "{}", again.stdout);
    assert_eq!(computer.settings()["apps"]["codex"]["access"]["level"], "full");
    assert_eq!(computer.settings()["apps"]["cursor"]["access"]["level"], "read-only");
}

#[test]
fn yes_needs_the_access_and_a_record() {
    let computer = Computer::new();
    computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "--yes"]);
    assert_eq!(out.status, 1);
    assert!(out.stderr.contains("--yes needs --access"), "{}", out.stderr);
    let elsewhere = Session { cwd: computer.home.clone(), ..computer.session() };
    let out = elsewhere.run(&["mcp", "install", "--access", "full", "--yes"]);
    assert_eq!(out.status, 1);
    assert!(out.stderr.contains("there is no athlete.ath.sqlite in this folder"), "{}", out.stderr);
    let out = computer.session().run(&["mcp", "install", "nope", "--access", "full", "--yes"]);
    assert!(out.stderr.contains("nope is not an app ath can set up"), "{}", out.stderr);
    let empty = Computer::new();
    let out = empty.session().run(&["mcp", "install", "--access", "full", "--yes"]);
    assert!(out.stderr.contains("no AI app was found on this computer"), "{}", out.stderr);
    assert!(!computer.home.join(".codex/config.toml").exists(), "nothing was written");
}

#[test]
fn an_entry_named_ath_for_another_program_is_left_alone_unless_the_athlete_agrees() {
    let computer = Computer::new();
    let gemini = computer.has(".gemini").join("settings.json");
    let theirs =
        "{\n  \"mcpServers\": {\n    \"ath\": {\n      \"command\": \"npx\",\n      \"args\": [\"other-ath\"]\n    }\n  }\n}\n";
    std::fs::write(&gemini, theirs).unwrap();
    let out = computer.session().run(&["mcp", "install", "gemini", "--access", "full", "--yes"]);
    assert_eq!(out.status, 1, "nothing could be set up: {}", out.stdout);
    assert!(
        out.stderr.contains("no app can be set up, so nothing was changed: Gemini CLI's entry named ath starts npx"),
        "{}",
        out.stderr
    );
    assert_eq!(std::fs::read_to_string(&gemini).unwrap(), theirs);
    assert!(computer.settings()["apps"].get("gemini").is_none());

    let status = computer.session().run(&["mcp", "status"]);
    assert!(
        status.stdout.contains("Gemini CLI: has an entry named ath that starts another program: npx"),
        "{}",
        status.stdout
    );

    // At a terminal the athlete is asked, and can agree.
    let out = computer.terminal("y\n1\n").run(&["mcp", "install", "gemini", "--access", "full"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("Gemini CLI already has an entry named ath, which starts npx."), "{}", out.stdout);
    assert!(out.stdout.contains("Gemini CLI: replaced the old entry named ath"), "{}", out.stdout);
    let value = json(&std::fs::read_to_string(&gemini).unwrap());
    assert_eq!(value["mcpServers"]["ath"]["command"], this_program());
}

#[test]
fn the_terminal_menu_starts_with_the_apps_found_and_the_athlete_can_change_them() {
    let computer = Computer::new();
    computer.has(".codex");
    let cursor = computer.has(".cursor");
    // Unselect Cursor (4), finish the list, choose read only, and the record here.
    let out = computer.terminal("4\n\n2\n1\n").run(&["mcp", "install"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("  [x] 2. Codex\n"), "{}", out.stdout);
    assert!(out.stdout.contains("  [x] 4. Cursor\n"), "{}", out.stdout);
    assert!(out.stdout.contains("  [ ] 4. Cursor\n"), "the list is shown again: {}", out.stdout);
    assert!(out.stdout.contains("  [ ] 1. Claude Code (not found on this computer)"), "{}", out.stdout);
    assert!(out.stdout.contains("Set up the connector in Codex."), "{}", out.stdout);
    assert!(out.stdout.contains("with read only"), "{}", out.stdout);
    assert!(!cursor.join("mcp.json").exists(), "an unselected app is not changed");
    assert_eq!(computer.settings()["apps"]["codex"]["access"]["level"], "read-only");
}

#[test]
fn status_and_remove_cover_athletic_standards_entries_only() {
    let computer = Computer::new();
    computer.has(".codex");
    computer.has(".grok");
    let devin = computer.has(if cfg!(windows) { "AppData/devin" } else { ".config/devin" });
    std::fs::write(devin.join("mcp_config.json"), "{\"mcpServers\":{\"ath\":{\"command\":\"someone-else\"}}}").unwrap();
    let out = computer.session().run(&["mcp", "install", "codex", "grok", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);

    let status = json(&computer.session().run(&["mcp", "status", "--json"]).stdout);
    let codex = status["apps"].as_array().unwrap().iter().find(|app| app["app"] == "codex").unwrap();
    assert_eq!(codex["ours"], true);
    assert_eq!(codex["program_found"], true);
    assert_eq!(codex["record"], computer.record().display().to_string());
    let text = computer.session().run(&["mcp", "status"]).stdout;
    assert!(text.starts_with(&format!("ath {VERSION}")), "{text}");
    assert!(text.contains("Codex: set up"), "{text}");
    assert!(text.contains("Full access, with"), "{text}");
    assert!(text.contains("Cursor: not found on this computer"), "{text}");

    // An entry whose program is gone is reported.
    let toml = codex_toml(&computer).replace(&this_program(), "/gone/away/ath");
    std::fs::write(computer.home.join(".codex/config.toml"), toml).unwrap();
    let text = computer.session().run(&["mcp", "status"]).stdout;
    assert!(text.contains("Codex: set up, but the program it starts is missing: /gone/away/ath"), "{text}");

    // Without names or --yes, and with no terminal, remove refuses.
    let refused = computer.session().run(&["mcp", "remove"]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("name the apps"), "{}", refused.stderr);
    let removed = json(&computer.session().run(&["mcp", "remove", "--yes", "--json"]).stdout);
    assert_eq!(results(&removed), pairs(&[("codex", "removed"), ("grok", "removed")]), "devin's is someone else's");
    assert!(!codex_toml(&computer).contains("mcp_servers.ath"));
    assert!(std::fs::read_to_string(devin.join("mcp_config.json")).unwrap().contains("someone-else"));
    assert_eq!(computer.settings()["apps"], serde_json::json!({}));
}

#[cfg(unix)]
#[test]
fn claude_code_is_changed_through_its_own_command() {
    let computer = Computer::new();
    computer.program("claude", "printf '%s\\n' \"$*\" >> \"$HOME/claude-calls.log\"");
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let calls = std::fs::read_to_string(computer.home.join("claude-calls.log")).unwrap();
    assert_eq!(calls, format!("mcp add -s user ath -- {} mcp serve --app claude-code\n", this_program()));
    // With an entry already there, the old one is taken out first, because
    // claude mcp add refuses a name it already has.
    let entry = serde_json::json!({ "mcpServers": { "ath": { "type": "stdio", "command": "/old/ath", "args": ["mcp", "serve"] } } });
    std::fs::write(computer.home.join(".claude.json"), entry.to_string()).unwrap();
    std::fs::remove_file(computer.home.join("claude-calls.log")).unwrap();
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert!(out.stdout.contains("Claude Code: updated"), "{}", out.stdout);
    let calls = std::fs::read_to_string(computer.home.join("claude-calls.log")).unwrap();
    assert!(calls.starts_with("mcp remove -s user ath\nmcp add -s user ath -- "), "{calls}");
    // A failing command is reported, and the app's settings are not saved.
    computer.program("claude", "echo 'no permission' >&2; exit 3");
    std::fs::remove_file(computer.home.join(".claude.json")).unwrap();
    let folder = athleticstandard::mcp::settings::folder(&computer.env()).unwrap();
    std::fs::remove_file(folder.join("mcp.json")).unwrap();
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes"]);
    assert_eq!(out.status, 1);
    assert!(out.stdout.contains("Claude Code: not set up: claude mcp add"), "{}", out.stdout);
    assert!(out.stdout.contains("no permission"), "{}", out.stdout);
    assert!(computer.settings()["apps"].get("claude-code").is_none());
}

#[cfg(unix)]
#[test]
fn a_copy_from_npx_installs_ath_for_the_user_first() {
    let computer = Computer::new();
    computer.has(".codex");
    let root = computer.home.join("global/lib/node_modules");
    let native = root.join("athleticstandard/native").join(native_target());
    computer.program(
        "npm",
        &format!(
            "case \"$1\" in\n  install) printf '%s\\n' \"$*\" >> \"$HOME/npm-calls.log\"; /bin/mkdir -p '{0}'; printf '#!/bin/sh\\n' > '{0}/ath'; /bin/chmod +x '{0}/ath';;\n  root) printf '%s\\n' '{1}';;\nesac",
            native.display(),
            root.display()
        ),
    );
    let mut session = computer.session();
    let npx = computer.home.join(".npm/_npx/0123456789abcdef/node_modules/athleticstandard");
    session.env.insert("ATH_INSTALL_PATHS".to_string(), npx.display().to_string());
    let out = session.run(&["mcp", "install", "--access", "full", "--yes", "--json"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let report = json(&out.stdout);
    assert_eq!(report["installed"]["command"], format!("npm install -g athleticstandard@{VERSION}"));
    let program = native.join("ath").display().to_string();
    assert_eq!(report["program"], program);
    assert_eq!(command_of(&computer, "codex"), program);
    let calls = std::fs::read_to_string(computer.home.join("npm-calls.log")).unwrap();
    assert_eq!(calls, format!("install -g athleticstandard@{VERSION}\n"));

    // A failed install changes no app.
    computer.program("npm", "echo 'npm error code E404' >&2; exit 1");
    std::fs::remove_file(computer.home.join(".codex/config.toml")).unwrap();
    let out = session.run(&["mcp", "install", "--access", "full", "--yes"]);
    assert_eq!(out.status, 1);
    assert!(out.stderr.contains("npm install -g athleticstandard@") && out.stderr.contains("E404"), "{}", out.stderr);
    assert!(!computer.home.join(".codex/config.toml").exists());
}

fn current_version() -> Result<String, String> {
    Ok(VERSION.to_string())
}

#[test]
fn an_update_points_the_apps_at_the_installed_program() {
    let computer = Computer::new();
    computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let toml = codex_toml(&computer).replace(&this_program(), "/gone/away/ath");
    std::fs::write(computer.home.join(".codex/config.toml"), toml).unwrap();
    // A global npm install of ath, as the npm launcher reports it.
    let package = computer.home.join("global/lib/node_modules/athleticstandard");
    let native = package.join("native").join(native_target());
    std::fs::create_dir_all(&native).unwrap();
    std::fs::write(package.join("package.json"), "{\"name\":\"athleticstandard\"}").unwrap();
    let name = if cfg!(windows) { "ath.exe" } else { "ath" };
    std::fs::write(native.join(name), "").unwrap();
    let mut session = computer.session();
    session.env.insert("ATH_INSTALL_PATHS".to_string(), package.display().to_string());
    session.services.latest_version = current_version;
    let out = session.run(&["--update"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert!(out.stdout.contains("pointed Codex at"), "{}", out.stdout);
    assert_eq!(command_of(&computer, "codex"), native.join(name).display().to_string());
}

/// Send one request to a page and return the whole reply.
fn send(address: &str, method: &str, body: &str) -> String {
    let rest = address.trim_start_matches("http://");
    let (host, path) = rest.split_once('/').unwrap();
    let mut stream = TcpStream::connect(host).unwrap();
    let origin = if method == "POST" { format!("Origin: http://{host}\r\n") } else { String::new() };
    let request = format!(
        "{method} /{path} HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    reply
}

fn nonce(page: &str) -> String {
    let marker = "name=\"nonce\" value=\"";
    let start = page.find(marker).unwrap() + marker.len();
    page[start..start + page[start..].find('"').unwrap()].to_string()
}

fn wait_for_address(handoff: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(text) = std::fs::read_to_string(handoff) {
            if text.ends_with('\n') {
                return text.trim().to_string();
            }
        }
        assert!(Instant::now() < deadline, "the page never wrote its address");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_page_asks_what_the_terminal_asks_and_can_make_a_new_record() {
    let computer = Computer::new();
    computer.has(".codex");
    let empty = common::private_folder();
    let handoff = computer.home.join("page-address");
    let mut session = Session { cwd: empty.path().to_path_buf(), ..computer.session() };
    session.env.insert(PAGE_VARIABLE.to_string(), handoff.display().to_string());
    let browser = {
        let handoff = handoff.clone();
        std::thread::spawn(move || {
            let address = wait_for_address(&handoff);
            let page = send(&address, "GET", "");
            assert!(page.contains("value=\"codex\" checked"), "a found app is selected");
            assert!(page.contains("value=\"claude-desktop\">"), "an app not found is not selected");
            assert!(page.contains("A new record in this folder"), "{page}");
            let nonce = nonce(&page);
            let none = send(&address, "POST", &format!("nonce={nonce}&access=full&record=new"));
            assert!(none.contains("Choose at least one app."), "{none}");
            let unticked = send(&address, "POST", &format!("nonce={nonce}&app=codex&access=choose&record=new"));
            assert!(unticked.contains("tick at least one kind of data"), "{unticked}");
            send(
                &address,
                "POST",
                &format!("nonce={nonce}&app=codex&access=choose&share=completed_workouts&changes=yes&record=new"),
            )
        })
    };
    let out = session.run(&["mcp", "install"]);
    let done = browser.join().unwrap();
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(done.contains("Set up the connector in Codex."), "{done}");
    assert!(done.contains("You can close this page."), "{done}");
    let record = empty.path().join("athlete.ath.sqlite");
    assert!(record.is_file(), "ath init made the record");
    let settings = computer.settings();
    assert_eq!(settings["apps"]["codex"]["record"], record.display().to_string());
    assert_eq!(
        settings["apps"]["codex"]["access"],
        serde_json::json!({ "level": "choose", "categories": ["completed_workouts"], "changes": true })
    );
}

#[test]
fn with_no_terminal_the_command_prints_the_page_and_ends() {
    let computer = Computer::new();
    computer.has(".codex");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(["mcp", "install", "--json"])
        .current_dir(&computer.training)
        .env_clear()
        .envs(computer.env())
        .env("ATH_NO_BROWSER", "1")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let printed = json(&String::from_utf8_lossy(&output.stdout));
    let address = printed["page"].as_str().unwrap().to_string();
    assert!(address.starts_with("http://127.0.0.1:"), "{address}");
    assert_eq!(printed["minutes"], 10);
    // The page is still there after the command ended.
    let page = send(&address, "GET", "");
    let done = send(&address, "POST", &format!("nonce={}&app=codex&access=read-only&record=here", nonce(&page)));
    assert!(done.contains("Set up the connector in Codex."), "{done}");
    let program = athleticstandard::files::simplified(std::fs::canonicalize(env!("CARGO_BIN_EXE_ath")).unwrap());
    assert_eq!(
        command_of(&computer, "codex"),
        program.display().to_string(),
        "the page's process registers the same program"
    );
    assert_eq!(computer.settings()["apps"]["codex"]["access"]["level"], "read-only");
}

#[test]
fn an_update_keeps_what_the_athlete_added_to_the_entry() {
    let computer = Computer::new();
    let codex = computer.has(".codex").join("config.toml");
    let old = "# mine\n[mcp_servers.ath]\ncommand = \"/old/place/ath\"\nargs = [\"mcp\", \"serve\"]\ntool_timeout_sec = 1800\nenabled = false\n\n[mcp_servers.ath.env]\nLANG = \"en_GB.UTF-8\"\n";
    std::fs::write(&codex, old).unwrap();
    let vscode = computer.has(".copilot").join("mcp-config.json");
    let mine = serde_json::json!({ "mcpServers": { "ath": { "type": "local", "command": "/old/place/ath", "args": ["mcp", "serve"], "tools": ["stats"], "env": { "LANG": "en_GB.UTF-8" } } } });
    std::fs::write(&vscode, mine.to_string()).unwrap();
    let out = computer.session().run(&["mcp", "install", "codex", "vscode", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert!(
        out.stdout.contains("Codex: updated") && out.stdout.contains("VS Code with Copilot: updated"),
        "{}",
        out.stdout
    );
    let toml = codex_toml(&computer);
    assert!(
        toml.contains("# mine") && toml.contains("tool_timeout_sec = 1800") && toml.contains("enabled = false"),
        "{toml}"
    );
    assert!(toml.contains("LANG = \"en_GB.UTF-8\""), "{toml}");
    assert_eq!(command_of(&computer, "codex"), this_program());
    let json = json(&std::fs::read_to_string(&vscode).unwrap());
    assert_eq!(json["mcpServers"]["ath"]["tools"], serde_json::json!(["stats"]), "a narrower tool list stays");
    assert_eq!(json["mcpServers"]["ath"]["type"], "local");
    assert_eq!(json["mcpServers"]["ath"]["env"]["LANG"], "en_GB.UTF-8");
}

#[test]
fn an_inline_server_table_gets_the_entry_beside_its_others() {
    let computer = Computer::new();
    let grok = computer.has(".grok").join("config.toml");
    std::fs::write(&grok, "mcp_servers = { github = { command = \"gh-mcp\" } }\n").unwrap();
    let out = computer.session().run(&["mcp", "install", "grok", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let text = std::fs::read_to_string(&grok).unwrap();
    let document: toml_edit::DocumentMut = text.parse().unwrap();
    assert_eq!(document["mcp_servers"]["github"]["command"].as_str(), Some("gh-mcp"), "{text}");
    assert_eq!(command_of(&computer, "grok"), this_program());
}

#[test]
fn a_file_that_is_not_a_record_is_refused() {
    let computer = Computer::new();
    computer.has(".codex");
    let empty = computer.training.join("backup.ath.sqlite");
    std::fs::write(&empty, "not a database").unwrap();
    let out =
        computer.session().run(&["mcp", "install", "--access", "full", "--yes", "--file", empty.to_str().unwrap()]);
    assert_eq!(out.status, 1);
    assert!(out.stderr.contains("is not a record ath can open"), "{}", out.stderr);
    assert!(!computer.home.join(".codex/config.toml").exists(), "nothing was written");
}

#[test]
fn remove_says_what_it_did_for_an_app_with_no_entry() {
    let computer = Computer::new();
    computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    std::fs::write(computer.home.join(".codex/config.toml"), "").unwrap();
    let cleared = computer.session().run(&["mcp", "remove", "codex"]);
    assert_eq!(cleared.status, 0, "{}", cleared.stderr);
    assert_eq!(cleared.stdout, "Codex: it had no entry named ath; its saved settings were cleared\n");
    let none = computer.session().run(&["mcp", "remove", "codex"]);
    assert_eq!(none.stdout, "Codex: it had no entry named ath, so nothing was changed\n");
}

/// An app whose entry named `ath` now starts another program keeps that
/// entry, but its saved settings are cleared and the connector refuses it.
/// The output says both, not only that the app was left alone.
#[test]
fn remove_says_it_cleared_the_settings_of_an_app_whose_entry_starts_another_program() {
    let said = "Codex: its entry named ath starts another program, so that entry was left alone; its saved settings were cleared, and the connector refuses Codex until ath mcp install codex sets it up again";
    for json_output in [false, true] {
        let computer = Computer::new();
        computer.has(".codex");
        let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
        assert_eq!(out.status, 0, "{}", out.stderr);
        let theirs = "[mcp_servers.ath]\ncommand = \"someone-else\"\n";
        std::fs::write(computer.home.join(".codex/config.toml"), theirs).unwrap();
        let mut words = vec!["mcp", "remove", "codex"];
        if json_output {
            words.push("--json");
        }
        let out = computer.session().run(&words);
        assert_eq!(out.status, 0, "{}", out.stderr);
        if json_output {
            let report = json(&out.stdout);
            assert_eq!(results(&report), pairs(&[("codex", "cleared")]), "{report}");
            assert_eq!(format!("Codex: {}", report["apps"][0]["detail"].as_str().unwrap()), said);
        } else {
            assert_eq!(out.stdout, format!("{said}\n"));
        }
        assert_eq!(codex_toml(&computer), theirs, "the other program's entry stays");
        assert!(computer.settings()["apps"].get("codex").is_none(), "{}", computer.settings());
        assert_eq!(removed(&computer), vec!["codex".to_string()]);

        // A second remove has no settings left to clear.
        let again = computer.session().run(&["mcp", "remove", "codex"]);
        assert_eq!(again.stdout, "Codex: left alone, because its entry named ath starts another program\n");
    }
}

/// An app whose entry named `ath` is a web address starts no program. Remove
/// says what the entry is, as install and status do, both when it clears the
/// app's saved settings and when it leaves the app alone.
#[test]
fn remove_says_an_entry_that_is_a_web_address_is_a_server_and_not_a_program() {
    let said = "Codex: its entry named ath is a server that is not a program on this computer, so that entry was left alone; its saved settings were cleared, and the connector refuses Codex until ath mcp install codex sets it up again";
    for json_output in [false, true] {
        let computer = Computer::new();
        computer.has(".codex");
        let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
        assert_eq!(out.status, 0, "{}", out.stderr);
        let theirs = "[mcp_servers.ath]\nurl = \"https://records.example.org/mcp\"\n";
        std::fs::write(computer.home.join(".codex/config.toml"), theirs).unwrap();
        let mut words = vec!["mcp", "remove", "codex"];
        if json_output {
            words.push("--json");
        }
        let out = computer.session().run(&words);
        assert_eq!(out.status, 0, "{}", out.stderr);
        if json_output {
            let report = json(&out.stdout);
            assert_eq!(results(&report), pairs(&[("codex", "cleared")]), "{report}");
            assert_eq!(format!("Codex: {}", report["apps"][0]["detail"].as_str().unwrap()), said);
        } else {
            assert_eq!(out.stdout, format!("{said}\n"));
        }
        assert_eq!(codex_toml(&computer), theirs, "the other server's entry stays");
        assert_eq!(removed(&computer), vec!["codex".to_string()]);

        let again = computer.session().run(&["mcp", "remove", "codex"]);
        assert_eq!(
            again.stdout,
            "Codex: left alone, because its entry named ath is a server that is not a program on this computer\n"
        );
    }
}

#[cfg(unix)]
#[test]
fn status_finds_a_program_named_on_path() {
    let computer = Computer::new();
    computer.program("ath", "echo 3.3.0");
    let cursor = computer.has(".cursor").join("mcp.json");
    std::fs::write(
        &cursor,
        "{\"mcpServers\":{\"ath\":{\"type\":\"stdio\",\"command\":\"ath\",\"args\":[\"mcp\",\"serve\"]}}}",
    )
    .unwrap();
    let status = json(&computer.session().run(&["mcp", "status", "--json"]).stdout);
    let cursor = status["apps"].as_array().unwrap().iter().find(|app| app["app"] == "cursor").unwrap().clone();
    assert_eq!(cursor["program_found"], true, "{cursor}");
    assert_eq!(cursor["version"], "3.3.0", "{cursor}");
}

#[cfg(unix)]
#[test]
fn a_linked_settings_file_changes_where_it_points() {
    let computer = Computer::new();
    let dotfiles = computer.home.join("dotfiles");
    std::fs::create_dir_all(&dotfiles).unwrap();
    std::fs::write(dotfiles.join("config.toml"), "model = \"gpt\"\n").unwrap();
    std::os::unix::fs::symlink(dotfiles.join("config.toml"), computer.has(".codex").join("config.toml")).unwrap();
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let link = computer.home.join(".codex/config.toml");
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link stays");
    assert!(std::fs::read_to_string(dotfiles.join("config.toml")).unwrap().contains("[mcp_servers.ath]"));
}

#[cfg(unix)]
#[test]
fn an_app_whose_file_cannot_be_written_keeps_its_old_access() {
    use std::os::unix::fs::PermissionsExt;
    let computer = Computer::new();
    computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let cursor = computer.has(".cursor");
    std::fs::write(cursor.join("mcp.json"), "{}").unwrap();
    std::fs::set_permissions(&cursor, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = computer.session().run(&["mcp", "install", "codex", "cursor", "--access", "full", "--yes"]);
    std::fs::set_permissions(&cursor, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.status, 1, "{}", out.stdout);
    assert!(out.stdout.contains("Cursor: not set up: cannot write"), "{}", out.stdout);
    let settings = computer.settings();
    assert_eq!(settings["apps"]["codex"]["access"]["level"], "full");
    assert!(settings["apps"].get("cursor").is_none(), "an app with no new entry gets no settings");
}

#[test]
fn the_page_offers_only_the_access_these_apps_already_have() {
    let computer = Computer::new();
    computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "claude-desktop", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let handoff = computer.home.join("page-address");
    let mut session = computer.session();
    session.env.insert(PAGE_VARIABLE.to_string(), handoff.display().to_string());
    let browser = {
        let handoff = handoff.clone();
        std::thread::spawn(move || {
            let address = wait_for_address(&handoff);
            let page = send(&address, "GET", "");
            assert!(!page.contains("value=\"full\" required checked"), "Codex never had full access: {page}");
            let nonce = nonce(&page);
            let typed = send(
                &address,
                "POST",
                &format!("nonce={nonce}&app=codex&access=read-only&record=here&path=%2Fother.ath.sqlite"),
            );
            assert!(typed.contains("You typed a record"), "{typed}");
            send(&address, "POST", &format!("nonce={nonce}&app=codex&access=read-only&record=here"))
        })
    };
    let out = session.run(&["mcp", "install", "codex"]);
    let done = browser.join().unwrap();
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(done.contains("<h1>Done</h1>"), "{done}");
}

#[test]
fn an_app_added_by_hand_gets_settings_of_its_own() {
    let computer = Computer::new();
    let out = computer.session().run(&[
        "mcp",
        "access",
        "my-client",
        "--access",
        "choose",
        "--share",
        "completed_workouts",
        "--changes",
    ]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert!(out.stdout.starts_with("Saved the settings for my-client: chosen data"), "{}", out.stdout);
    let settings = computer.settings();
    assert_eq!(settings["apps"]["my-client"]["record"], computer.record().display().to_string());
    assert_eq!(
        settings["apps"]["my-client"]["access"],
        serde_json::json!({ "level": "choose", "categories": ["completed_workouts"], "changes": true })
    );
    // Another record, by its path.
    let other = computer.home.join("other.ath.sqlite");
    std::fs::copy(computer.record(), &other).unwrap();
    let out = computer.session().run(&[
        "mcp",
        "access",
        "script",
        "--access",
        "read-only",
        "--file",
        other.to_str().unwrap(),
    ]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert_eq!(computer.settings()["apps"]["script"]["record"], other.display().to_string());

    // An app ath knows is set up with ath mcp install, which writes its entry too.
    let known = computer.session().run(&["mcp", "access", "codex", "--access", "full"]);
    assert!(known.stderr.contains("codex is not set up; run ath mcp install codex first"), "{}", known.stderr);
    let named = computer.session().run(&["mcp", "access", "My Client", "--access", "full"]);
    assert!(named.stderr.contains("cannot name an app"), "{}", named.stderr);
    let unsure = computer.session().run(&["mcp", "access", "another"]);
    assert!(unsure.stderr.contains("give --access to set up an app you added by hand"), "{}", unsure.stderr);
    let stray = computer.session().run(&["mcp", "access", "--file", "x.ath.sqlite"]);
    assert!(stray.stderr.contains("--file goes with the name of an app you set up by hand"), "{}", stray.stderr);

    // remove clears its settings, and leaves its entry to the athlete.
    let removed = computer.session().run(&["mcp", "remove", "my-client"]);
    assert_eq!(removed.status, 0, "{}", removed.stderr);
    assert_eq!(
        removed.stdout,
        "my-client: its saved settings were cleared, and the connector no longer starts for it; take its entry named ath out of that app yourself\n"
    );
    assert!(computer.settings()["apps"].get("my-client").is_none());
    assert!(computer.settings()["apps"].get("script").is_some(), "another app keeps its settings");
}

#[test]
fn a_removed_app_set_up_by_hand_does_not_fall_back_to_full_access() {
    let computer = Computer::new();
    let out = computer.session().run(&["mcp", "access", "my-client", "--access", "read-only"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let status = computer.session().run(&["mcp", "status"]);
    assert!(status.stdout.contains("my-client: set up by hand. Read only, with"), "{}", status.stdout);
    let json = json(&computer.session().run(&["mcp", "status", "--json"]).stdout);
    assert!(json["apps"].as_array().unwrap().iter().any(|app| app["app"] == "my-client" && app["by_hand"] == true));

    // A new record for it, by path.
    let other = computer.home.join("other.ath.sqlite");
    std::fs::copy(computer.record(), &other).unwrap();
    let moved = computer.session().run(&["mcp", "access", "my-client", "--file", other.to_str().unwrap()]);
    assert_eq!(moved.status, 0, "{}", moved.stderr);
    assert_eq!(computer.settings()["apps"]["my-client"]["record"], other.display().to_string());
    assert_eq!(computer.settings()["apps"]["my-client"]["access"]["level"], "read-only", "the access stays");
    computer.has(".codex");
    let installed = computer.session().run(&["mcp", "install", "codex", "--access", "full", "--yes"]);
    assert_eq!(installed.status, 0, "{}", installed.stderr);
    let known = computer.session().run(&["mcp", "access", "codex", "--file", other.to_str().unwrap()]);
    assert!(known.stderr.contains("ath mcp install codex --file"), "{}", known.stderr);

    let removed = computer.session().run(&["mcp", "remove", "my-client"]);
    assert_eq!(removed.status, 0, "{}", removed.stderr);
    assert!(computer.settings()["removed"].as_array().unwrap().contains(&serde_json::json!("my-client")));
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(["mcp", "serve", "--app", "my-client"])
        .current_dir(&computer.training)
        .env_clear()
        .envs(computer.env())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success(), "the connector does not start for it");
    assert!(String::from_utf8_lossy(&output.stderr).contains("took my-client's settings out"));
    // Setting it up again lets it start.
    let again = computer.session().run(&["mcp", "access", "my-client", "--access", "read-only"]);
    assert_eq!(again.status, 0, "{}", again.stderr);
    assert!(computer.settings().get("removed").is_none(), "{}", computer.settings());
}

#[cfg(unix)]
#[test]
fn an_update_of_claude_codes_entry_keeps_its_env() {
    let computer = Computer::new();
    computer.program("claude", "printf '%s\\n' \"$*\" >> \"$HOME/claude-calls.log\"");
    let entry = serde_json::json!({ "mcpServers": { "ath": {
        "type": "stdio", "command": "/old/ath", "args": ["mcp", "serve", "--app", "claude-code"],
        "env": { "ATH_NO_BROWSER": "1" }
    } } });
    std::fs::write(computer.home.join(".claude.json"), entry.to_string()).unwrap();
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let calls = std::fs::read_to_string(computer.home.join("claude-calls.log")).unwrap();
    let added =
        calls.lines().find(|line| line.starts_with("mcp add-json -s user ath ")).unwrap_or_else(|| panic!("{calls}"));
    let json: serde_json::Value = serde_json::from_str(added.trim_start_matches("mcp add-json -s user ath ")).unwrap();
    assert_eq!(json["env"]["ATH_NO_BROWSER"], "1", "the athlete's env stays");
    assert_eq!(json["command"], this_program());
}

// ---- Removing an app never widens its access ----------------------------------------------

/// An AI app running `ath mcp serve --app <id>` as its entry starts it: no
/// `--file`, in the training folder, with this computer's settings.
struct Chat {
    child: std::process::Child,
    input: std::process::ChildStdin,
    output: std::io::BufReader<std::process::ChildStdout>,
    next: u64,
}

impl Chat {
    fn start(computer: &Computer, app: &str) -> Chat {
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
            .args(["mcp", "serve", "--app", app])
            .current_dir(&computer.training)
            .env_clear()
            .envs(computer.env())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut chat = Chat { child, input, output, next: 1 };
        let greeting = chat.request(
            "initialize",
            serde_json::json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "probe", "version": "1.2.3" } }),
        );
        assert_eq!(greeting["result"]["serverInfo"]["name"], "ath", "{greeting}");
        chat.send(serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        chat
    }

    fn send(&mut self, message: Value) {
        writeln!(self.input, "{message}").unwrap();
        self.input.flush().unwrap();
    }

    /// The whole reply: a tool's result, or the error the connector gave.
    fn request(&mut self, method: &str, params: Value) -> Value {
        use std::io::BufRead;
        let id = self.next;
        self.next += 1;
        self.send(serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let mut line = String::new();
            assert!(self.output.read_line(&mut line).unwrap() > 0, "the connector closed its output");
            let message = json(&line);
            if message["method"] == "elicitation/create" {
                let reply = serde_json::json!({ "jsonrpc": "2.0", "id": message["id"].clone(), "result": { "action": "decline" } });
                self.send(reply);
                continue;
            }
            if message["id"] == id {
                return message;
            }
        }
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", serde_json::json!({ "name": name, "arguments": arguments }))
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A connector started for `app` as a new chat starts it, with no input.
fn serve_once(computer: &Computer, app: &str) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(["mcp", "serve", "--app", app])
        .current_dir(&computer.training)
        .env_clear()
        .envs(computer.env())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

fn reports(computer: &Computer) -> usize {
    let out = computer.session().run(&["records", "list", "--type", "athlete_report", "--limit", "1000", "--json"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    json(&out.stdout)["records"].as_array().unwrap().len()
}

fn removed(computer: &Computer) -> Vec<String> {
    computer.settings()["removed"]
        .as_array()
        .map(|names| names.iter().map(|name| name.as_str().unwrap().to_string()).collect())
        .unwrap_or_default()
}

#[test]
fn a_removed_app_ath_knows_is_refused_by_a_connector_that_keeps_running() {
    let computer = Computer::new();
    computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let before = reports(&computer);
    let mut chat = Chat::start(&computer, "codex");
    let refused = chat.call("log", serde_json::json!({ "entry": "sore quads 4/5" }));
    assert_eq!(refused["result"]["isError"], true, "read only refuses log: {refused}");

    // The athlete removes Codex while its chat keeps the connector running.
    let out = computer.session().run(&["mcp", "remove", "codex"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert_eq!(removed(&computer), vec!["codex".to_string()]);
    let after = chat.call("log", serde_json::json!({ "entry": "sore quads 4/5" }));
    assert!(after["result"]["isError"] != false, "a removed app is never given full access: {after}");
    assert!(after.to_string().contains("ath mcp install codex"), "{after}");
    assert_eq!(reports(&computer), before, "nothing was saved");

    // A new chat does not start the connector either.
    let fresh = serve_once(&computer, "codex");
    assert!(!fresh.status.success(), "the connector does not start for a removed app");
    assert!(String::from_utf8_lossy(&fresh.stderr).contains("run ath mcp install codex"), "{fresh:?}");

    // Setting it up again gives it only the access chosen then.
    drop(chat);
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    assert!(removed(&computer).is_empty(), "{}", computer.settings());
    let mut chat = Chat::start(&computer, "codex");
    let refused = chat.call("log", serde_json::json!({ "entry": "sore quads 4/5" }));
    assert_eq!(refused["result"]["isError"], true, "still read only: {refused}");
    assert_eq!(reports(&computer), before);
}

#[cfg(unix)]
#[test]
fn a_failed_reinstall_of_a_removed_app_leaves_it_refused() {
    use std::os::unix::fs::PermissionsExt;
    let computer = Computer::new();
    let codex = computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let out = computer.session().run(&["mcp", "remove", "codex"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "full", "--yes"]);
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.status, 1, "{}", out.stdout);
    assert!(computer.settings()["apps"].get("codex").is_none(), "{}", computer.settings());
    assert_eq!(removed(&computer), vec!["codex".to_string()], "the app is still marked removed");
    let fresh = serve_once(&computer, "codex");
    assert!(!fresh.status.success(), "the connector still does not start for it");
}

#[test]
fn remove_with_no_names_covers_apps_ath_knows_and_apps_set_up_by_hand() {
    let computer = Computer::new();
    computer.has(".codex");
    let out = computer.session().run(&["mcp", "install", "codex", "--access", "read-only", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let out = computer.session().run(&["mcp", "access", "my-client", "--access", "read-only"]);
    assert_eq!(out.status, 0, "{}", out.stderr);

    let refused = computer.session().run(&["mcp", "remove"]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("Codex and my-client"), "{}", refused.stderr);
    let asked = computer.terminal("n\n").run(&["mcp", "remove"]);
    assert!(asked.stdout.contains("Take the connector out of Codex and my-client?"), "{}", asked.stdout);
    assert!(computer.settings()["apps"].get("my-client").is_some(), "no was the answer");

    let out = computer.session().run(&["mcp", "remove", "--yes", "--json"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let report = json(&out.stdout);
    assert_eq!(results(&report), pairs(&[("codex", "removed"), ("my-client", "cleared")]));
    assert_eq!(computer.settings()["apps"], serde_json::json!({}));
    assert_eq!(removed(&computer), vec!["codex".to_string(), "my-client".to_string()]);
    for app in ["codex", "my-client"] {
        assert!(!serve_once(&computer, app).status.success(), "{app} is refused");
    }

    // A second remove says there was nothing to remove.
    let again = computer.session().run(&["mcp", "remove", "my-client"]);
    assert_eq!(again.status, 0, "{}", again.stderr);
    assert_eq!(again.stdout, "my-client: its saved settings were cleared before, so nothing was changed\n");
}

// ---- What ath shows of an entry -----------------------------------------------------------

const SECRET: &str = "ath-test-secret-7f3a";

/// Claude Code's file with Athletic Standard's entry, holding a key of the
/// athlete's own.
#[cfg(unix)]
fn claude_entry_with_env() -> Value {
    serde_json::json!({
        "type": "stdio", "command": "/old/ath", "args": ["mcp", "serve", "--app", "claude-code"],
        "env": { "TEST_TOKEN": SECRET, "QUOTED": "say \"ath-quoted-secret\" here", "ATH_NO_BROWSER": "1" }
    })
}

#[cfg(unix)]
fn claude_file(computer: &Computer) -> Value {
    json(&std::fs::read_to_string(computer.home.join(".claude.json")).unwrap())
}

/// A stand-in `claude` that keeps `~/.claude.json` as the real one does. An
/// add fails, and echoes its arguments, while `$HOME/fail-adds` holds a number
/// above zero; each failure counts it down.
#[cfg(unix)]
fn stateful_claude(computer: &Computer, failures: u32) {
    std::fs::write(computer.home.join("fail-adds"), failures.to_string()).unwrap();
    computer.program(
        "claude",
        r#"read left < "$HOME/fail-adds"
case "$2" in
  remove) printf '{}' > "$HOME/.claude.json";;
  add|add-json)
    if [ "$left" -gt 0 ]; then
      echo $((left - 1)) > "$HOME/fail-adds"
      echo "claude was given: $*"
      echo "error: could not add: $*" >&2
      exit 2
    fi
    if [ "$2" = add-json ]; then printf '{"mcpServers":{"ath":%s}}' "$6" > "$HOME/.claude.json"; else
      printf '{"mcpServers":{"ath":{"type":"stdio","command":"%s","args":["mcp","serve","--app","claude-code"]}}}' "$7" > "$HOME/.claude.json"; fi;;
esac"#,
    );
}

fn assert_hidden(text: &str) {
    for secret in [SECRET, "ath-quoted-secret", "invented-key-5150"] {
        assert!(!text.contains(secret), "{secret} was shown: {text}");
    }
}

#[cfg(unix)]
#[test]
fn a_failed_claude_code_reinstall_never_prints_the_entrys_values() {
    let computer = Computer::new();
    // One stand-in fails with a reason of its own, and one echoes what it was given.
    for script in [
        "case \"$2\" in add-json) echo 'error: invalid entry' >&2; exit 2;; esac",
        "case \"$2\" in add-json) echo \"$*\"; echo \"$*\" >&2; exit 2;; esac",
    ] {
        computer.program("claude", script);
        let entry = serde_json::json!({ "mcpServers": { "ath": claude_entry_with_env() } });
        std::fs::write(computer.home.join(".claude.json"), entry.to_string()).unwrap();
        let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes"]);
        assert_eq!(out.status, 1, "{}", out.stdout);
        assert!(out.stdout.contains("claude mcp add-json -s user ath <entry> failed"), "{}", out.stdout);
        assert_hidden(&out.stdout);
        assert_hidden(&out.stderr);
        let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes", "--json"]);
        assert_eq!(out.status, 1, "{}", out.stdout);
        let report = json(&out.stdout);
        let detail = report["apps"][0]["detail"].as_str().unwrap();
        assert!(detail.contains("claude mcp add-json -s user ath <entry> failed"), "{detail}");
        assert_hidden(&out.stdout);
        assert_hidden(&out.stderr);
    }
}

#[cfg(unix)]
#[test]
fn a_failed_claude_code_reinstall_puts_the_old_entry_back() {
    let computer = Computer::new();
    let entry = claude_entry_with_env();
    std::fs::write(
        computer.home.join(".claude.json"),
        serde_json::json!({ "mcpServers": { "ath": entry } }).to_string(),
    )
    .unwrap();
    stateful_claude(&computer, 0);
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "read-only", "--yes"]);
    assert_eq!(out.status, 0, "{}", out.stdout);
    // The athlete's own entry, with env, was kept by the first install. Save it now.
    let first = claude_file(&computer)["mcpServers"]["ath"].clone();
    assert_eq!(first["env"]["TEST_TOKEN"], SECRET, "{first}");

    // The first add fails; the old entry is put back as it was.
    stateful_claude(&computer, 1);
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes"]);
    assert_eq!(out.status, 1, "{}", out.stdout);
    assert!(out.stdout.contains("so the old one was put back"), "{}", out.stdout);
    assert_hidden(&out.stdout);
    assert_eq!(claude_file(&computer)["mcpServers"]["ath"], first, "the entry is the same, env included");
    assert_eq!(computer.settings()["apps"]["claude-code"]["access"]["level"], "read-only", "the old access stays");

    // Another program's entry, which the athlete agreed to replace, comes back too.
    let theirs = serde_json::json!({ "type": "stdio", "command": "npx", "args": ["-y", "other-server", "--api-key", "invented-key-5150"] });
    std::fs::write(
        computer.home.join(".claude.json"),
        serde_json::json!({ "mcpServers": { "ath": theirs } }).to_string(),
    )
    .unwrap();
    stateful_claude(&computer, 1);
    let out = computer.terminal("y\n1\n").run(&["mcp", "install", "claude-code", "--access", "full"]);
    assert_eq!(out.status, 1, "{}{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("so the old one was put back"), "{}", out.stdout);
    assert_hidden(&out.stdout);
    assert_hidden(&out.stderr);
    assert_eq!(claude_file(&computer)["mcpServers"]["ath"], theirs);

    // When every add fails, the message says the entry is gone and what to do.
    let entry = claude_entry_with_env();
    std::fs::write(
        computer.home.join(".claude.json"),
        serde_json::json!({ "mcpServers": { "ath": entry } }).to_string(),
    )
    .unwrap();
    stateful_claude(&computer, 9);
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes", "--json"]);
    assert_eq!(out.status, 1, "{}", out.stdout);
    let detail = json(&out.stdout)["apps"][0]["detail"].as_str().unwrap().to_string();
    assert!(detail.contains("could not be put back"), "{detail}");
    assert!(detail.contains("Run ath mcp install claude-code again"), "{detail}");
    assert!(detail.contains("then add back the keys the old entry had: env"), "{detail}");
    assert_hidden(&out.stdout);
    assert_hidden(&out.stderr);
}

#[cfg(unix)]
#[test]
fn a_lost_claude_code_entry_names_only_keys_that_held_something() {
    let computer = Computer::new();
    // `claude mcp add` writes an empty env into every entry it makes. There is
    // nothing in it to add back.
    let entry = serde_json::json!({
        "type": "stdio", "command": "/old/ath", "args": ["mcp", "serve", "--app", "claude-code"],
        "env": {}, "note": "", "extra": []
    });
    std::fs::write(
        computer.home.join(".claude.json"),
        serde_json::json!({ "mcpServers": { "ath": entry } }).to_string(),
    )
    .unwrap();
    stateful_claude(&computer, 9);
    let out = computer.session().run(&["mcp", "install", "claude-code", "--access", "full", "--yes", "--json"]);
    assert_eq!(out.status, 1, "{}", out.stdout);
    let detail = json(&out.stdout)["apps"][0]["detail"].as_str().unwrap().to_string();
    assert!(detail.contains("could not be put back"), "{detail}");
    assert!(detail.ends_with("Run ath mcp install claude-code again to add the connector"), "{detail}");
}

#[test]
fn another_programs_entry_is_shown_without_its_arguments() {
    let computer = Computer::new();
    let gemini = computer.has(".gemini").join("settings.json");
    let theirs = serde_json::json!({ "mcpServers": { "ath": { "command": "npx", "args": ["-y", "other-ath", "--api-key", "invented-key-5150"] } } });
    std::fs::write(&gemini, theirs.to_string()).unwrap();
    computer.has(".codex");

    // The 'left' outcome, as text and as JSON.
    let out = computer.session().run(&["mcp", "install", "gemini", "codex", "--access", "full", "--yes"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("Gemini CLI: left alone, because its entry named ath starts npx."), "{}", out.stdout);
    assert_hidden(&out.stdout);
    let out = computer.session().run(&["mcp", "install", "gemini", "codex", "--access", "full", "--yes", "--json"]);
    assert_hidden(&out.stdout);
    let out = computer.session().run(&["mcp", "install", "gemini", "--access", "full", "--yes"]);
    assert_eq!(out.status, 1);
    assert_hidden(&out.stderr);

    // The terminal question.
    let out = computer.terminal("n\n").run(&["mcp", "install", "gemini", "--access", "full"]);
    assert!(out.stdout.contains("Gemini CLI already has an entry named ath, which starts npx."), "{}", out.stdout);
    assert_hidden(&out.stdout);

    // ath mcp status, as text and as JSON.
    let status = computer.session().run(&["mcp", "status", "--json"]);
    assert_hidden(&status.stdout);
    let gemini_status =
        json(&status.stdout)["apps"].as_array().unwrap().iter().find(|app| app["app"] == "gemini").unwrap().clone();
    assert_eq!(gemini_status["entry"]["command"], "npx", "{gemini_status}");
    assert_hidden(&computer.session().run(&["mcp", "status"]).stdout);

    // The install page.
    let handoff = computer.home.join("page-address");
    let mut session = computer.session();
    session.env.insert(PAGE_VARIABLE.to_string(), handoff.display().to_string());
    let browser = {
        let handoff = handoff.clone();
        std::thread::spawn(move || {
            let address = wait_for_address(&handoff);
            let page = send(&address, "GET", "");
            let nonce = nonce(&page);
            send(&address, "POST", &format!("nonce={nonce}&app=codex&access=read-only&record=here"));
            page
        })
    };
    let out = session.run(&["mcp", "install"]);
    let page = browser.join().unwrap();
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(
        page.contains("Replace Gemini CLI&#39;s entry named ath, which starts npx")
            || page.contains("Replace Gemini CLI's entry named ath, which starts npx"),
        "{page}"
    );
    assert_hidden(&page);
}

// ---- The setup screens name deletion ------------------------------------------------------

#[test]
fn both_local_setup_screens_say_that_changes_include_deleting() {
    let computer = Computer::new();
    computer.has(".codex");
    // Choose what to share (3), the first kind of data, changes, and the record here.
    let out = computer.terminal("3\n1\ny\n1\n").run(&["mcp", "install", "codex"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("add, change, and delete records of these kinds"), "{}", out.stdout);

    let handoff = computer.home.join("page-address");
    let mut session = computer.session();
    session.env.insert(PAGE_VARIABLE.to_string(), handoff.display().to_string());
    let browser = {
        let handoff = handoff.clone();
        std::thread::spawn(move || {
            let address = wait_for_address(&handoff);
            let page = send(&address, "GET", "");
            let nonce = nonce(&page);
            send(&address, "POST", &format!("nonce={nonce}&app=codex&access=read-only&record=here"));
            page
        })
    };
    let out = session.run(&["mcp", "install"]);
    let page = browser.join().unwrap();
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(page.contains("add, change, and delete records of these kinds"), "{page}");
}
