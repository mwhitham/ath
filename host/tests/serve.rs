//! `ath-host serve` as an operator runs it: the settings come from a file or from
//! the `ATH_HOST_SETTINGS` environment variable, and the host stops cleanly on
//! SIGTERM, which container platforms send, and on Ctrl-C (SIGINT).

mod support;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use ath_host::config::SETTINGS_VARIABLE;
use serde_json::{json, Value};

const HOST: &str = env!("CARGO_BIN_EXE_ath-host");
const DISCLOSURE: &str = "Test host started by the serve tests, storing records in a temporary folder.";

/// Settings for a host on a free loopback port that keeps records in `data`.
fn settings(data: &Path, jwks: &str) -> Value {
    json!({
        "listen": "127.0.0.1:0",
        "public_url": support::AUDIENCE,
        "data_directory": data,
        "storage": { "kind": "directory" },
        "sign_in": { "issuer": support::ISSUER, "audience": support::AUDIENCE, "jwks_uri": jwks },
        "operator_disclosure": DISCLOSURE,
    })
}

/// A running `ath-host serve`, its address, and the lines it writes to standard error.
struct Running {
    child: Child,
    address: String,
    lines: Receiver<String>,
}

impl Running {
    /// Wait for a line on standard error that contains `text`.
    fn wait_for_line(&self, text: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left).unwrap_or_else(|_| panic!("ath-host did not write `{text}`"));
            if line.contains(text) {
                return line;
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Start `ath-host serve` and wait until it listens.
fn start(mut command: Command) -> Running {
    let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (send, lines) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            eprintln!("{line}");
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut running = Running { child, address: String::new(), lines };
    let line = running.wait_for_line(" listening on ");
    running.address = line.split(" listening on ").nth(1).unwrap().trim().to_string();
    running
}

/// A command that runs the host with no settings in the environment, so each
/// test names the source it uses.
fn host_command() -> Command {
    let mut command = Command::new(HOST);
    command.env_remove(SETTINGS_VARIABLE);
    command
}

/// The stop signals. Windows has no signals to send; there `ath-host` stops on
/// Ctrl-C only.
#[cfg(unix)]
mod signals {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::{Command, ExitStatus};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::time::{Duration, Instant};

    use serde_json::Value;

    use super::{host_command, settings, start, support, Running};

    /// Wait for the host to exit, and give its status.
    fn wait_for_exit(host: &mut Running) -> ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = host.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "ath-host did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A key server that holds its answer until the test releases it, so a
    /// request that needs the signing keys is still open when the host is told to
    /// stop. It reports when the host's request for the keys arrives.
    fn held_key_server() -> (String, Receiver<()>, Sender<()>) {
        let keys = ureq::get(&support::key_server()).call().unwrap().into_string().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (arrived, arrival) = channel();
        let (release, released) = channel::<()>();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                head.push(byte[0]);
            }
            arrived.send(()).unwrap();
            released.recv().unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{keys}",
                keys.len()
            )
            .unwrap();
        });
        (format!("http://{address}/jwks.json"), arrival, release)
    }

    /// Send `signal` to the host while a request is open. The host must stop
    /// taking connections, answer the open request, and then exit with success.
    fn finishes_the_open_request_and_stops_on(signal: &str) {
        let folder = support::temporary("ath-host-stop-");
        let (jwks, arrival, release) = held_key_server();
        let file = folder.join("ath-host.json");
        std::fs::write(&file, settings(&folder.join("data"), &jwks).to_string()).unwrap();
        let mut command = host_command();
        command.arg("serve").arg("--config").arg(&file);
        let mut host = start(command);

        // A signed-in request makes the host fetch its signing keys. The key server
        // holds them, so the request stays open.
        let url = format!("http://{}/v1/me", host.address);
        let token = support::token("athlete-who-asks-during-a-stop", support::ATHLETE_APP);
        let open = std::thread::spawn(move || {
            let answer = ureq::get(&url)
                .set("Authorization", &format!("Bearer {token}"))
                .call()
                .expect("the open request was answered");
            (answer.status(), answer.into_json::<Value>().unwrap())
        });
        arrival.recv_timeout(Duration::from_secs(30)).expect("the host asked for its signing keys");

        let sent = Command::new("kill").arg(format!("-{signal}")).arg(host.child.id().to_string()).status().unwrap();
        assert!(sent.success(), "kill -{signal} failed");
        host.wait_for_line("ath-host is stopping");

        // The host takes no new connections, and still runs for the open request.
        let deadline = Instant::now() + Duration::from_secs(10);
        while TcpStream::connect(&host.address).is_ok() {
            assert!(Instant::now() < deadline, "ath-host still takes new connections after SIG{signal}");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(host.child.try_wait().unwrap().is_none(), "ath-host exited before the open request finished");

        release.send(()).unwrap();
        let (answered, me) = open.join().unwrap();
        assert_eq!(answered, 200);
        assert_eq!(me["client_id"], support::ATHLETE_APP);

        let status = wait_for_exit(&mut host);
        assert!(status.success(), "ath-host exited with {status} after SIG{signal}");
        host.wait_for_line("ath-host stopped");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A computer link is not a connection the server waits for. On SIGTERM
    /// the host still closes each link with the reason that it is stopping,
    /// and writes down when it last saw the computer, before it exits (spec
    /// section 15.6).
    #[test]
    fn serve_closes_computer_links_before_it_exits() {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::Message;

        let folder = support::temporary("ath-host-stop-link-");
        let mut settings = settings(&folder.join("data"), &support::key_server());
        settings["operator"] = serde_json::json!({
            "name": "The test operator", "contact": "operator@example.org", "services": []
        });
        settings["connector"] =
            serde_json::json!({ "pages_client_id": support::PAGES_APP, "computer_client_id": support::COMPUTER_APP });
        // Anyone may join, so this new person may link a computer.
        settings["open_enrollment"] = serde_json::json!(true);
        let file = folder.join("ath-host.json");
        std::fs::write(&file, settings.to_string()).unwrap();
        let mut command = host_command();
        command.arg("serve").arg("--config").arg(&file);
        let mut host = start(command);

        let record = folder.join("athlete.ath.sqlite");
        let store = athleticstandard::store::Store::create(&record, Default::default()).unwrap();
        let database_id = store.metadata().database_id.clone();
        drop(store);
        let address = format!("ws://{}/v1/links", host.address);
        let token = support::token("athlete-with-a-computer", support::COMPUTER_APP);
        let hello = serde_json::json!({ "type": "hello", "protocol": athleticstandard::mcp::link::PROTOCOL,
            "ath_version": "3.3.0", "database_id": database_id });
        let mut socket = support::runtime().block_on(async {
            let mut request = address.into_client_request().unwrap();
            request.headers_mut().insert("Authorization", format!("Bearer {token}").parse().unwrap());
            let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            socket.send(Message::Text(hello.to_string().into())).await.unwrap();
            let welcome = socket.next().await.unwrap().unwrap();
            assert!(welcome.to_text().unwrap().contains("welcome"), "{welcome:?}");
            socket
        });
        // Linked at one time, last seen at a later one.
        std::thread::sleep(Duration::from_millis(50));

        let sent = Command::new("kill").arg("-TERM").arg(host.child.id().to_string()).status().unwrap();
        assert!(sent.success(), "kill -TERM failed");
        let closed = support::runtime().block_on(async {
            loop {
                match tokio::time::timeout(Duration::from_secs(30), socket.next()).await {
                    Ok(Some(Ok(Message::Close(frame)))) => return frame.map(|frame| u16::from(frame.code)),
                    Ok(Some(Ok(_))) => continue,
                    other => panic!("the link ended without a close: {other:?}"),
                }
            }
        });
        assert_eq!(closed, Some(1001), "the computer heard that the host is stopping");
        let status = wait_for_exit(&mut host);
        assert!(status.success(), "ath-host exited with {status}");
        host.wait_for_line("ath-host stopped");

        let db = ath_host::db::Db::open_local(&folder.join("data").join("host.sqlite")).unwrap();
        let directory = support::runtime().block_on(ath_host::directory::Directory::open(db)).unwrap();
        let principal = support::runtime()
            .block_on(directory.principal(support::ISSUER, "athlete-with-a-computer", None))
            .unwrap()
            .principal_id;
        let links = support::runtime().block_on(directory.computer_links(&principal)).unwrap();
        assert_eq!(links.len(), 1);
        assert!(links[0].last_seen_at > links[0].linked_at, "the host wrote down when it last saw the computer");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Docker, Railway, and other container platforms stop a program with SIGTERM.
    #[test]
    fn serve_finishes_the_open_request_and_stops_on_sigterm() {
        finishes_the_open_request_and_stops_on("TERM");
    }

    /// Ctrl-C in a terminal sends SIGINT.
    #[test]
    fn serve_finishes_the_open_request_and_stops_on_sigint() {
        finishes_the_open_request_and_stops_on("INT");
    }
}

/// Settings in `ATH_HOST_SETTINGS` work without a file. A relative data folder is
/// read from the folder the host starts in.
#[test]
fn serve_reads_its_settings_from_the_environment() {
    let folder = support::temporary("ath-host-settings-");
    let mut command = host_command();
    command
        .arg("serve")
        .current_dir(&folder)
        .env(SETTINGS_VARIABLE, settings(Path::new("records"), &support::key_server()).to_string());
    let host = start(command);
    let capabilities: Value =
        ureq::get(&format!("http://{}/v1/capabilities", host.address)).call().unwrap().into_json().unwrap();
    assert_eq!(capabilities["operator_disclosure"], DISCLOSURE);
    assert_eq!(capabilities["storage"], "directory");
    assert!(
        folder.join("records").join("host.sqlite").is_file(),
        "the host keeps its directory in the relative folder"
    );
    drop(host);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Run a host command that must fail, and give its standard error.
fn refused(mut command: Command) -> String {
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(1), "the command did not fail: {output:?}");
    String::from_utf8(output.stderr).unwrap()
}

/// Settings in both places are refused, so the host never runs with settings the
/// operator did not mean.
#[test]
fn settings_in_a_file_and_in_the_environment_are_refused() {
    let folder = support::temporary("ath-host-settings-");
    let file = folder.join("ath-host.json");
    let text = settings(&folder.join("data"), &support::key_server()).to_string();
    std::fs::write(&file, &text).unwrap();
    let mut command = host_command();
    command.arg("serve").arg("--config").arg(&file).env(SETTINGS_VARIABLE, &text);
    let message = refused(command);
    assert!(
        message.contains("the settings are in --config and in ATH_HOST_SETTINGS; give them in one place"),
        "{message}"
    );
    assert!(!folder.join("data").exists(), "the host started");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A mistake in the variable names the variable, as a mistake in a file names the
/// file. The host refuses an unknown field there too.
#[test]
fn a_mistake_in_the_environment_settings_names_the_variable() {
    let folder = support::temporary("ath-host-settings-");
    let mut misspelled = settings(&folder.join("data"), &support::key_server());
    misspelled["open_enrolment"] = json!(true);
    let mut command = host_command();
    command.arg("serve").env(SETTINGS_VARIABLE, misspelled.to_string());
    let message = refused(command);
    assert!(
        message.starts_with("ath-host: ATH_HOST_SETTINGS is not a valid configuration: unknown field `open_enrolment`"),
        "{message}"
    );
    assert!(!folder.join("data").exists(), "the host started");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// With no settings anywhere, the host prints its usage, which names both sources.
#[test]
fn without_settings_the_host_prints_its_usage() {
    let output = host_command().arg("serve").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let usage = String::from_utf8(output.stderr).unwrap();
    assert!(usage.contains("ath-host serve [--config <file>]"), "{usage}");
    assert!(usage.contains("from the ATH_HOST_SETTINGS environment variable"), "{usage}");
}

/// The install guide shows what `ath-host` prints with no command, and says it
/// lists every command. The two stay the same.
#[test]
fn the_install_guide_shows_the_usage_the_host_prints() {
    let output = host_command().output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let printed = String::from_utf8(output.stderr).unwrap();
    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/developers/host/install-and-start.mdx");
    let page = std::fs::read_to_string(guide).unwrap();
    let after = page.split("Run `ath-host` with no command to list every command it has:").nth(1).unwrap();
    let block = after.split("```text\n").nth(1).unwrap().split("```").next().unwrap();
    let shown: Vec<&str> = block.lines().map(|line| line.strip_prefix("    ").unwrap_or(line)).collect();
    assert_eq!(shown.join("\n").trim_end(), printed.trim_end());
}
