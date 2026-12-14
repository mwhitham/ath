//! Prompts through a real terminal (spec section 13.2). The built `ath`
//! runs with its standard input, output, and error on a pseudoterminal, so
//! it sees a terminal the way it does for a person. The prompt texts are
//! command-behavior.md S15 and S18 to S20. Other tests use pipes or the
//! in-process terminal in `cli_runtime.rs`.
//!
//! While a prompt waits, no write lock may be held (spec section 8): another
//! connection writes during the wait, and the command then applies or
//! refuses its plan by the rules of that command.
//!
//! A hidden key prompt reads standard input with echo off. Ctrl-C ends it
//! and the terminal settings come back.
//!
//! Every wait has a timeout, so a hang fails the test instead of blocking.

#![cfg(unix)]

mod common;
#[path = "../connect/tests/support/fake_server.rs"]
mod fake_server;

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::raw::{c_char, c_int};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use common::{fixture, private_folder, RESULT};
use fake_server::{Answer, FakeServer, Seen};

const TIMEOUT: Duration = Duration::from_secs(30);
const DEMO_DATABASE_ID: &str = "01890f3e-e7d3-7cc0-88c8-000000000001";
const WRITE_PROMPT: &str = "Write these records? [y] yes  [n] no ";
const MIGRATE_PROMPT: &str = "Create a verified backup and apply this migration? [y] yes  [n] no ";
const GARMIN_KEY_PROMPT: &str = "Paste your Garmin personal API key: ";
const VERCEL_KEY_PROMPT: &str = "Paste your vercel key: ";
/// An invented key.
const GARMIN_KEY: &str = "invented-garmin-key-48";

extern "C" {
    fn posix_openpt(flags: c_int) -> c_int;
    fn grantpt(fd: c_int) -> c_int;
    fn unlockpt(fd: c_int) -> c_int;
    fn ptsname(fd: c_int) -> *mut c_char;
}

const O_RDWR: c_int = 2;
#[cfg(target_os = "linux")]
const O_NOCTTY: c_int = 0o400;
#[cfg(target_os = "macos")]
const O_NOCTTY: c_int = 0x20000;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const O_NOCTTY: c_int = 0;

/// `ptsname` returns a shared buffer, so one test at a time calls it.
static PTSNAME: Mutex<()> = Mutex::new(());

/// A new pseudoterminal: its controlling side and the path of its terminal side.
fn open_pseudoterminal() -> (File, PathBuf) {
    // SAFETY: each call is checked. The descriptor is owned by the returned
    // File from here on. `ptsname` is called under a lock and its string is
    // copied before the lock is released.
    unsafe {
        let fd = posix_openpt(O_RDWR | O_NOCTTY);
        assert!(fd >= 0, "posix_openpt: {}", std::io::Error::last_os_error());
        let master = File::from_raw_fd(fd);
        assert_eq!(grantpt(fd), 0, "grantpt: {}", std::io::Error::last_os_error());
        assert_eq!(unlockpt(fd), 0, "unlockpt: {}", std::io::Error::last_os_error());
        let _guard = PTSNAME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let name = ptsname(fd);
        assert!(!name.is_null(), "ptsname: {}", std::io::Error::last_os_error());
        let path = PathBuf::from(std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned());
        (master, path)
    }
}

/// What the terminal has shown so far, and whether the program closed it.
#[derive(Default)]
struct Screen {
    bytes: Vec<u8>,
    closed: bool,
}

/// `ath` running on a pseudoterminal.
struct Running {
    child: Child,
    master: File,
    screen: Arc<(Mutex<Screen>, Condvar)>,
    /// The path of the terminal side.
    slave_path: PathBuf,
    /// The terminal settings before the program started.
    initial: libc::termios,
}

fn start(cwd: &Path, args: &[&str]) -> Running {
    start_program(env!("CARGO_BIN_EXE_ath"), cwd, args, |_| {})
}

/// `ath` run by a shell that owns the pseudoterminal as its controlling
/// terminal, as a person's shell does. The terminal turns Ctrl-C into a
/// signal for both. After `ath` exits, the shell prints its exit status and
/// waits for a line, so the terminal stays open with the settings `ath` left.
fn start_in_shell(cwd: &Path, args: &[&str], configure: impl FnOnce(&mut Command)) -> Running {
    // The shell lives through Ctrl-C, so it can report what `ath` did.
    const SCRIPT: &str = "trap : INT; \"$@\"; echo \"ath exited with status $?\"; read -r line";
    let mut words = vec!["-c", SCRIPT, "sh", env!("CARGO_BIN_EXE_ath")];
    words.extend_from_slice(args);
    start_program("/bin/sh", cwd, &words, |command| {
        own_the_terminal(command);
        configure(command);
    })
}

/// `program` on a new pseudoterminal, with `configure` run on the command
/// before it starts.
fn start_program(program: &str, cwd: &Path, args: &[&str], configure: impl FnOnce(&mut Command)) -> Running {
    let (master, slave_path) = open_pseudoterminal();
    let slave = open_terminal_side(&slave_path);
    let initial = settings_of(&slave);
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .env("TZ", "UTC")
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave.try_clone().unwrap()))
        .stderr(Stdio::from(slave));
    configure(&mut command);
    let child = command.spawn().unwrap();
    // Only the program holds the terminal side now, so the controlling side
    // reads an end when the program exits.
    drop(command);

    let screen = Arc::new((Mutex::new(Screen::default()), Condvar::new()));
    let shared = Arc::clone(&screen);
    let mut reader = master.try_clone().unwrap();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        loop {
            // Linux reports EIO once the terminal side is closed.
            let read = reader.read(&mut buffer).unwrap_or(0);
            let (lock, changed) = &*shared;
            let mut screen = lock.lock().unwrap();
            if read == 0 {
                screen.closed = true;
                changed.notify_all();
                return;
            }
            screen.bytes.extend_from_slice(&buffer[..read]);
            changed.notify_all();
        }
    });
    Running { child, master, screen, slave_path, initial }
}

/// The terminal side of a pseudoterminal, opened without becoming this
/// process's controlling terminal.
fn open_terminal_side(path: &Path) -> File {
    std::fs::OpenOptions::new().read(true).write(true).custom_flags(O_NOCTTY).open(path).unwrap()
}

#[cfg(target_os = "macos")]
const TIOCSCTTY: libc::c_ulong = 0x2000_7461; // _IO('t', 97) in <sys/ttycom.h>
#[cfg(not(target_os = "macos"))]
use libc::TIOCSCTTY;

/// Start the program in a new session that owns the pseudoterminal as its
/// controlling terminal.
fn own_the_terminal(command: &mut Command) {
    // SAFETY: setsid and ioctl are safe to call between fork and exec. The
    // pseudoterminal is already standard input when this runs.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// A pseudoterminal's settings, read through its terminal side. macOS does
/// not report them through the controlling side.
fn settings_of(terminal: &File) -> libc::termios {
    // SAFETY: `termios` is plain data, and tcgetattr fills it in.
    let mut settings: libc::termios = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::tcgetattr(terminal.as_raw_fd(), &mut settings) };
    assert_eq!(result, 0, "tcgetattr: {}", std::io::Error::last_os_error());
    settings
}

impl Running {
    /// The text shown so far, with the terminal's `\r\n` line ends as `\n`.
    fn text(&self) -> String {
        let screen = self.screen.0.lock().unwrap();
        String::from_utf8_lossy(&screen.bytes).replace("\r\n", "\n")
    }

    /// Wait until the screen shows `text`, or fail after the timeout.
    fn wait_for(&self, text: &str) {
        let (lock, changed) = &*self.screen;
        let deadline = Instant::now() + TIMEOUT;
        let mut screen = lock.lock().unwrap();
        loop {
            if String::from_utf8_lossy(&screen.bytes).replace("\r\n", "\n").contains(text) {
                return;
            }
            let now = Instant::now();
            assert!(
                !screen.closed && now < deadline,
                "the terminal never showed {text:?}; it showed:\n{}",
                String::from_utf8_lossy(&screen.bytes)
            );
            screen = changed.wait_timeout(screen, deadline - now).unwrap().0;
        }
    }

    /// Type a line, as a person would after reading the prompt.
    fn answer(&mut self, line: &str) {
        self.type_bytes(format!("{line}\n").as_bytes());
    }

    /// Type keys, such as Ctrl-C, without pressing Enter.
    fn type_bytes(&mut self, bytes: &[u8]) {
        self.master.write_all(bytes).unwrap();
        self.master.flush().unwrap();
    }

    /// The terminal settings now. Read them only while the program holds
    /// the terminal open: macOS resets them when the terminal side is opened
    /// again after every copy was closed.
    fn settings(&self) -> libc::termios {
        settings_of(&open_terminal_side(&self.slave_path))
    }

    /// Wait for the program to exit and the terminal to close. Returns the
    /// exit status and everything the terminal showed.
    fn finish(mut self) -> (i32, String) {
        self.wait_until_closed()
    }

    /// [`Running::finish`], keeping the terminal open to read its settings.
    fn wait_until_closed(&mut self) -> (i32, String) {
        let deadline = Instant::now() + TIMEOUT;
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                panic!("ath did not exit; the terminal showed:\n{}", self.text());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let (lock, changed) = &*self.screen;
        let mut screen = lock.lock().unwrap();
        while !screen.closed {
            let now = Instant::now();
            assert!(now < deadline, "the terminal stayed open after ath exited");
            screen = changed.wait_timeout(screen, deadline - now).unwrap().0;
        }
        drop(screen);
        (status.code().unwrap_or(-1), self.text())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // A failed test must not leave a program waiting at a prompt.
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The database revision and record count, read with an independent connection.
fn contents(database: &Path) -> (i64, i64) {
    let connection = rusqlite::Connection::open(database).unwrap();
    let revision = connection
        .query_row("SELECT current_revision FROM database_state WHERE singleton_id = 1", [], |row| row.get(0))
        .unwrap();
    let records = connection.query_row("SELECT COUNT(*) FROM records", [], |row| row.get(0)).unwrap();
    (revision, records)
}

/// Take the write lock with an independent connection, write, and commit.
/// A command that held the write lock would make this fail after one second.
fn write_from_another_connection(database: &Path) {
    let connection = rusqlite::Connection::open(database).unwrap();
    connection.busy_timeout(Duration::from_secs(1)).unwrap();
    connection
        .execute_batch(
            "BEGIN IMMEDIATE;
             UPDATE database_state SET current_revision = current_revision + 1 WHERE singleton_id = 1;
             COMMIT;",
        )
        .expect("another connection could not write while ath waited at a prompt");
}

/// A private copy of the 2.1.0 demo database, at SQL schema step 4.
fn copy_demo(folder: &Path) -> PathBuf {
    let path = folder.join("athlete.ath.sqlite");
    std::fs::copy(common::demo_database(), &path).unwrap();
    athleticstandard::files::set_owner_only(&path).unwrap();
    path
}

fn schema_step(database: &Path) -> u32 {
    let connection = rusqlite::Connection::open(database).unwrap();
    connection.query_row("SELECT sql_schema_version FROM database_metadata", [], |row| row.get(0)).unwrap()
}

fn folder_names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_write_confirmed_with_y_is_written_after_another_writer_commits() {
    let folder = private_folder();
    let database = fixture(folder.path()).path;
    let (revision, records) = contents(&database);
    let file = database.display().to_string();
    let mut running = start(folder.path(), &["log", "--file", &file, "Easy", "aerobic", "session."]);
    running.wait_for(WRITE_PROMPT);
    // No write lock is held while the prompt waits. A log only adds new
    // records, so another writer's change does not make it stale; 2.1.0
    // wrote it too.
    write_from_another_connection(&database);
    running.answer("y");
    let (status, text) = running.finish();
    assert_eq!(status, 0, "{text}");
    assert!(text.contains(&format!("wrote 1 record at database revision {}\n", revision + 2)), "{text}");
    assert_eq!(contents(&database), (revision + 2, records + 1));
}

#[test]
fn a_write_refused_with_n_writes_nothing() {
    let folder = private_folder();
    let database = fixture(folder.path()).path;
    let before = contents(&database);
    let file = database.display().to_string();
    let mut running = start(folder.path(), &["log", "--file", &file, "Easy", "aerobic", "session."]);
    running.wait_for(WRITE_PROMPT);
    running.answer("n");
    let (status, text) = running.finish();
    assert_eq!(status, 0, "{text}");
    assert!(text.ends_with(&format!("{WRITE_PROMPT}n\nnothing written\n")), "{text}");
    assert_eq!(contents(&database), before);
}

#[test]
fn a_stale_delete_is_refused_after_the_record_changed_during_the_prompt() {
    let folder = private_folder();
    let database = fixture(folder.path()).path;
    let file = database.display().to_string();
    let mut running = start(folder.path(), &["delete", RESULT, "--revision", "1", "--file", &file]);
    running.wait_for("Delete this record from current views? [y] yes  [n] no ");
    write_from_another_connection(&database);

    // A second process deletes the same record while the first one waits.
    let mut other = Command::new(env!("CARGO_BIN_EXE_ath"))
        .args(["delete", RESULT, "--revision", "1", "--yes", "--file", &file])
        .current_dir(folder.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + TIMEOUT;
    while other.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the second delete waited for a lock");
        std::thread::sleep(Duration::from_millis(20));
    }
    let other = other.wait_with_output().unwrap();
    assert_eq!(other.status.code(), Some(0), "{}", String::from_utf8_lossy(&other.stderr));
    let after_other = contents(&database);

    running.answer("y");
    let (status, text) = running.finish();
    assert_eq!(status, 1, "{text}");
    // The delete checks the record at its expected revision when it writes
    // (semantic-rules.md S11), so the plan made before the wait is refused.
    assert!(text.ends_with(&format!("ath: Record is already deleted: {RESULT}\n")), "{text}");
    assert_eq!(contents(&database), after_other, "the refused delete wrote nothing");
}

#[test]
fn migrate_asks_for_the_database_id_and_refuses_a_wrong_one() {
    let folder = private_folder();
    let database = copy_demo(folder.path());
    let before = std::fs::read(&database).unwrap();
    let file = database.display().to_string();
    let question = format!("Type the database ID {DEMO_DATABASE_ID} to confirm migration: ");

    let mut wrong = start(folder.path(), &["migrate", "--yes", "--file", &file]);
    wrong.wait_for(&question);
    wrong.answer("01890f3e-e7d3-7cc0-88c8-000000000002");
    let (status, text) = wrong.finish();
    assert_eq!(status, 1, "{text}");
    assert!(
        text.ends_with("ath: second confirmation did not exactly match the database ID; nothing was migrated\n"),
        "{text}"
    );
    assert_eq!(std::fs::read(&database).unwrap(), before, "nothing was migrated");
    // The preview reads the file read-only, which keeps WAL sidecars (spec
    // section 7), so only a backup would show a change here.
    let names = folder_names(folder.path());
    assert!(names.iter().all(|name| !name.contains("backup")), "a refused migration made a backup: {names:?}");

    let mut typed = start(folder.path(), &["migrate", "--yes", "--file", &file]);
    typed.wait_for(&question);
    typed.answer(DEMO_DATABASE_ID);
    let (status, text) = typed.finish();
    assert_eq!(status, 0, "{text}");
    assert!(
        text.contains(&format!(
            "\nmigrated SQL schema 4 to {} with verified backup at ",
            athleticstandard::store::SQL_SCHEMA_VERSION
        )),
        "{text}"
    );
    assert_eq!(schema_step(&database), athleticstandard::store::SQL_SCHEMA_VERSION);
}

#[test]
fn a_migration_on_open_needs_both_answers() {
    let folder = private_folder();
    let database = copy_demo(folder.path());
    let before = std::fs::read(&database).unwrap();
    let names = folder_names(folder.path());
    let file = database.display().to_string();
    let question = format!("Type the database ID {DEMO_DATABASE_ID} to confirm migration: ");

    let mut wrong = start(folder.path(), &["log", "--file", &file, "Easy", "aerobic", "session."]);
    wrong.wait_for(MIGRATE_PROMPT);
    wrong.answer("y");
    wrong.wait_for(&question);
    wrong.answer("not the database ID");
    let (status, text) = wrong.finish();
    assert_eq!(status, 1, "{text}");
    assert!(
        text.ends_with("ath: second confirmation did not exactly match the database ID; nothing was migrated\n"),
        "{text}"
    );
    assert!(!text.contains(WRITE_PROMPT), "{text}");
    assert_eq!(std::fs::read(&database).unwrap(), before, "nothing was migrated");
    assert_eq!(folder_names(folder.path()), names, "no backup or other file was made");

    let mut confirmed = start(folder.path(), &["log", "--file", &file, "Easy", "aerobic", "session."]);
    confirmed.wait_for(MIGRATE_PROMPT);
    confirmed.answer("yes");
    confirmed.wait_for(&question);
    confirmed.answer(DEMO_DATABASE_ID);
    confirmed.wait_for(&format!(
        "migrated SQL schema 4 to {} with verified backup at ",
        athleticstandard::store::SQL_SCHEMA_VERSION
    ));
    confirmed.wait_for(WRITE_PROMPT);
    confirmed.answer("y");
    let (status, text) = confirmed.finish();
    assert_eq!(status, 0, "{text}");
    assert!(text.contains("wrote 1 record at database revision 4\n"), "{text}");
    assert_eq!(schema_step(&database), athleticstandard::store::SQL_SCHEMA_VERSION);
}

#[test]
fn json_at_a_terminal_never_asks() {
    let folder = private_folder();
    let database = fixture(folder.path()).path;
    let before = contents(&database);
    let file = database.display().to_string();
    // Nothing is typed. A prompt would wait until the timeout fails the test.
    let (status, text) =
        start(folder.path(), &["log", "--json", "--file", &file, "Easy", "aerobic", "session."]).finish();
    assert_eq!(status, 0, "{text}");
    assert!(text.starts_with('{') && !text.contains("[y] yes"), "{text}");
    assert_eq!(contents(&database), before);

    let older = private_folder();
    let demo = copy_demo(older.path());
    let demo_file = demo.display().to_string();
    let original = std::fs::read(&demo).unwrap();
    let (status, text) =
        start(older.path(), &["delete", RESULT, "--revision", "1", "--json", "--file", &demo_file]).finish();
    assert_eq!(status, 1, "{text}");
    assert_eq!(
        text,
        format!(
            "ath: Database SQL schema 4 must be upgraded to {} before other commands can run. Run ath migrate.\n",
            athleticstandard::store::SQL_SCHEMA_VERSION
        )
    );
    let (status, text) = start(older.path(), &["migrate", "--json", "--yes", "--file", &demo_file]).finish();
    assert_eq!(status, 0, "{text}");
    assert!(text.contains("\"write_confirmed\": false") && !text.contains("Type the database ID"), "{text}");
    assert_eq!(std::fs::read(&demo).unwrap(), original, "nothing was migrated");
}

/// 3.0.0 spec section 8: at a terminal, `ath log` says how many follow-up
/// questions there are and asks each one. Enter skips a question, and a
/// skipped answer saves nothing in its place.
#[test]
fn log_asks_each_follow_up_question_and_enter_skips_it() {
    let folder = private_folder();
    let database = fixture(folder.path()).path;
    let before = contents(&database);
    let file = database.display().to_string();
    let mut running = start(folder.path(), &["log", "--file", &file, "I just did a 405 lb back squat one-rep max"]);
    running.wait_for("2 follow-up questions. Press Enter to skip any of them.");
    running.wait_for("1 of 2: Was the 405 lb back squat one full repetition, with no help? [yes / no] ");
    running.answer("yes");
    running
        .wait_for("2 of 2: Should this be the back squat one-rep max that percentages are planned from? [yes / no] ");
    running.answer("");
    running.wait_for(WRITE_PROMPT);
    let shown = running.text();
    assert!(shown.contains("one_full_rep = yes (answered)"), "{shown}");
    assert!(shown.contains("follow-up questions: 1"), "the skipped question is still listed: {shown}");
    running.answer("y");
    let (status, text) = running.finish();
    assert_eq!(status, 0, "{text}");
    assert!(text.contains("wrote 1 record"), "the skipped question saves no maximum: {text}");
    let after = contents(&database);
    assert_eq!(after.1, before.1 + 1);
}

/// Fails unless two sets of terminal settings are the same.
///
/// `PENDIN` is left out of the comparison. It is not a setting a program
/// chooses: the system sets it when typed input is waiting while the terminal
/// switches mode, as macOS does after the prompt restores line input.
fn assert_same_settings(now: &libc::termios, before: &libc::termios) {
    let flags = |settings: &libc::termios| {
        (settings.c_iflag, settings.c_oflag, settings.c_cflag, settings.c_lflag & !libc::PENDIN, settings.c_cc.to_vec())
    };
    assert_eq!(flags(now), flags(before), "the terminal settings were not put back");
}

/// A hidden key prompt reads the key from standard input, shows none of it,
/// and the command goes on. 3.2.0 locked standard input a second time here
/// and waited forever. `ath connect garmin` asks for the key when
/// GARMIN_PERSONAL_API_KEY is not set. The fake Garmin refuses every key, so
/// nothing reaches the password store.
#[test]
fn a_hidden_key_prompt_reads_the_typed_key_and_the_command_goes_on() {
    let server = FakeServer::start(|_: &Seen| Answer::text(401, "no"));
    let folder = private_folder();
    let mut running = start_in_shell(folder.path(), &["connect", "garmin"], |command| {
        command.env("ATH_CONNECT_BASE_URL", &server.root).env_remove("GARMIN_PERSONAL_API_KEY");
    });
    running.wait_for(GARMIN_KEY_PROMPT);
    // Echo goes off before the prompt is written.
    assert_eq!(running.settings().c_lflag & libc::ECHO, 0, "echo is on while the prompt waits");
    running.answer(GARMIN_KEY);
    running.wait_for("ath exited with status 1\n");
    assert_same_settings(&running.settings(), &running.initial);
    running.answer("");
    let (status, text) = running.finish();
    assert_eq!(status, 0, "{text}");
    assert!(
        text.contains(&format!("{GARMIN_KEY_PROMPT}\nath: Garmin did not accept the key, so nothing was saved")),
        "{text}"
    );
    assert!(!text.contains(GARMIN_KEY), "the terminal showed the key: {text}");
    let authorization = format!("ApiKey {GARMIN_KEY}");
    assert!(
        server.seen().iter().any(|seen| seen.header("authorization") == Some(authorization.as_str())),
        "the typed key did not reach Garmin: {:?}",
        server.seen()
    );
}

/// Ctrl-C ends a hidden key prompt: the terminal settings come back, and
/// nothing is saved.
#[test]
fn ctrl_c_ends_a_hidden_key_prompt_and_restores_the_terminal() {
    let folder = private_folder();
    let mut running = start_in_shell(folder.path(), &["key", "set", "vercel"], |_| {});
    running.wait_for(VERCEL_KEY_PROMPT);
    let hidden = running.settings();
    assert_eq!(hidden.c_lflag & libc::ECHO, 0, "echo is on while the prompt waits");
    assert_ne!(hidden.c_lflag & libc::ISIG, 0, "the terminal would not turn Ctrl-C into a signal");
    running.type_bytes(b"invented-half-key");
    running.type_bytes(&[hidden.c_cc[libc::VINTR]]);
    running.wait_for(&format!("{VERCEL_KEY_PROMPT}\nath: nothing was saved.\nath exited with status 1\n"));
    assert_same_settings(&running.settings(), &running.initial);
    running.answer("");
    let (status, text) = running.finish();
    assert_eq!(status, 0, "{text}");
    assert!(!text.contains("invented-half-key"), "the terminal showed the key: {text}");
}
