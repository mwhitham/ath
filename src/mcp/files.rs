//! Files the athlete sends in a hosted chat, such as a photo of a whiteboard or
//! a meal (spec section 12.7, D384).
//!
//! A hosted tool never names a file on the athlete's computer. Instead the chat
//! app gives the host a download address for each file the athlete sent, in the
//! `photos` input of `log` and `correct`. The host downloads each one and passes
//! its bytes in [`ToolCall::files`](super::handler::ToolCall). The computer
//! writes them to a private folder for this one call, attaches them as
//! `ath log --attachment` does, and removes the folder when the call ends.

use std::path::{Path, PathBuf};

use crate::input_policy::MAX_ATTACHMENT_BYTES;
use crate::json::{Map, Value};

use super::catalog::ToolSpec;
use super::handler::CallFile;

/// The input that holds the chat app's file objects, on a hosted connector only.
pub const PHOTOS: &str = "photos";

/// The start of the name of each call's private folder in the temporary
/// folder. `ath mcp link --run` removes old ones a process left when it was
/// ended during a call.
pub const FOLDER_PREFIX: &str = "ath-received-";

/// The most files one call may carry.
pub const MOST_FILES: usize = 10;

/// The most bytes the files of one call may hold together. It is the limit for
/// one attachment, so a call always fits one message on the link.
pub const MOST_BYTES: u64 = MAX_ATTACHMENT_BYTES;

/// True for a tool that attaches files.
pub fn attaches(tool: &ToolSpec) -> bool {
    matches!(tool.path, ["log"] | ["correct"])
}

/// The `photos` input of a hosted `log` or `correct`: the file objects ChatGPT
/// passes for files the athlete uploaded, each with a download address and an
/// ID, and maybe a media type and a name.
pub fn photos_schema() -> Value {
    serde_json::json!({
        "type": "array",
        "description": "the photos or PDF files the athlete sent in this chat, as the chat app gives them; the host downloads each one and attaches it. PNG, JPEG, WebP, or PDF, at most 10 files and 25 MiB together",
        "items": {
            "type": "object",
            "properties": {
                "download_url": { "type": "string", "description": "the address the chat app gives for the file" },
                "file_id": { "type": "string", "description": "the chat app's ID for the file" },
                "mime_type": { "type": "string", "description": "the file's media type, if the app gives it" },
                "file_name": { "type": "string", "description": "the file's name, if the app gives it" }
            },
            "required": ["download_url", "file_id"],
            "additionalProperties": false
        }
    })
}

/// One file the chat app offers in `photos`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    /// The address to download it from. It must use HTTPS.
    pub download_url: String,
    pub file_id: String,
    pub file_name: Option<String>,
}

/// Take the `photos` input out of a hosted call's inputs, checked. A host
/// downloads each file and passes its bytes in [`ToolCall::files`](super::handler::ToolCall).
pub fn take_photos(inputs: &mut Map<String, Value>) -> Result<Vec<Offered>, String> {
    let Some(value) = inputs.remove(PHOTOS) else { return Ok(Vec::new()) };
    let items = value.as_array().ok_or_else(|| format!("{PHOTOS} must be a list of the chat app's file objects"))?;
    if items.len() > MOST_FILES {
        return Err(format!("a call can attach at most {MOST_FILES} files, so nothing was saved"));
    }
    items
        .iter()
        .map(|item| {
            let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_string);
            let download_url = text("download_url").ok_or_else(|| format!("each of {PHOTOS} needs a download_url"))?;
            if !download_url.starts_with("https://") {
                return Err(format!("a file's download_url must use https://, so nothing was saved: {download_url}"));
            }
            let file_id = text("file_id").ok_or_else(|| format!("each of {PHOTOS} needs a file_id"))?;
            Ok(Offered { download_url, file_id, file_name: text("file_name") })
        })
        .collect()
}

/// The files of one call, written to a private folder that is removed when this
/// value is dropped.
pub struct Received {
    folder: PathBuf,
    /// Each file's path, in the order the call gave them.
    pub paths: Vec<PathBuf>,
}

impl Drop for Received {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Check the files a call carries and write them where the command can read
/// them. `None` when the call carries none.
pub fn receive(tool: &ToolSpec, files: &[CallFile]) -> Result<Option<Received>, String> {
    if files.is_empty() {
        return Ok(None);
    }
    if !attaches(tool) {
        return Err(format!("{} takes no files; only log and correct attach what the athlete sent", tool.name()));
    }
    if files.len() > MOST_FILES {
        return Err(format!("a call can attach at most {MOST_FILES} files, so nothing was saved"));
    }
    let mut decoded = Vec::new();
    let mut total: u64 = 0;
    for file in files {
        let bytes = crate::protocol::base64_decode(&file.data)
            .ok_or_else(|| format!("{} did not arrive as base64 text, so nothing was saved", shown_name(&file.name)))?;
        total += bytes.len() as u64;
        if total > MOST_BYTES {
            return Err(format!(
                "the files hold more than {} MiB together, so nothing was saved",
                MOST_BYTES / (1024 * 1024)
            ));
        }
        if crate::files::attachments::sniff_media_type(&bytes).is_none() {
            return Err(format!(
                "{} is not a PNG, JPEG, WebP, or PDF file, so nothing was saved",
                shown_name(&file.name)
            ));
        }
        decoded.push((file_name(&file.name), bytes));
    }
    // The command refuses a path that passes through a link, and the temporary
    // folder is one on macOS (`/var` is `/private/var`).
    let base = std::fs::canonicalize(std::env::temp_dir()).map_err(|error| error.to_string())?;
    let folder = base.join(format!("{FOLDER_PREFIX}{}", uuid::Uuid::new_v4().simple()));
    private_folder(&folder)?;
    let mut received = Received { folder, paths: Vec::new() };
    for (index, (name, bytes)) in decoded.into_iter().enumerate() {
        // One folder for each file keeps its own name, even when two match.
        let inner = received.folder.join(index.to_string());
        private_folder(&inner)?;
        let path = inner.join(name);
        write_private(&path, &bytes)?;
        received.paths.push(path);
    }
    Ok(Some(received))
}

/// The file's name without any folder, safe to write: letters, digits, and a few
/// marks, at most 200 bytes with its extension kept. A name with nothing left is
/// `photo`.
fn file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let kept: String =
        last.chars().filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '(' | ')')).collect();
    let kept = kept.trim().trim_start_matches('.').to_string();
    if kept.is_empty() {
        return "photo".to_string();
    }
    within_bytes(&kept, NAME_BYTES)
}

/// The most bytes a file name may have. File systems allow 255; this leaves
/// room and keeps names readable.
const NAME_BYTES: usize = 200;

/// `name` cut to at most `limit` bytes at a character boundary, keeping its
/// extension, such as `.jpg`.
fn within_bytes(name: &str, limit: usize) -> String {
    if name.len() <= limit {
        return name.to_string();
    }
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if name.len() - dot <= 10 && dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    let mut kept = String::new();
    for character in stem.chars() {
        if kept.len() + character.len_utf8() + extension.len() > limit {
            break;
        }
        kept.push(character);
    }
    format!("{kept}{extension}")
}

/// The name for a message.
fn shown_name(name: &str) -> String {
    let name = file_name(name);
    if name == "photo" {
        "a file".to_string()
    } else {
        name
    }
}

fn private_folder(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        builder
    };
    #[cfg(not(unix))]
    let builder = std::fs::DirBuilder::new();
    builder.create(path).map_err(|error| format!("cannot make a folder for the files: {error}"))
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    options
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|error| format!("cannot write a file the athlete sent: {error}"))
}

/// Standard base64 with padding, for tests and for a host that passes files.
pub fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::catalog;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    fn file(name: &str, bytes: &[u8]) -> CallFile {
        CallFile { name: name.into(), data: base64_encode(bytes) }
    }

    #[test]
    fn files_are_written_privately_and_removed_after_the_call() {
        let log = catalog::find("log").unwrap();
        let received =
            receive(log, &[file("../../whiteboard.png", PNG), file("whiteboard.png", PNG)]).unwrap().unwrap();
        assert_eq!(received.paths.len(), 2);
        for path in &received.paths {
            assert_eq!(path.file_name().unwrap(), "whiteboard.png", "the name is kept, without folders");
            assert_eq!(std::fs::read(path).unwrap(), PNG);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
            }
        }
        let folder = received.folder.clone();
        drop(received);
        assert!(!folder.exists(), "the folder goes with the call");
    }

    #[test]
    fn a_long_name_is_cut_to_fit_a_file_system_and_keeps_its_extension() {
        let long = format!("{}.jpg", "練習".repeat(60));
        let name = file_name(&long);
        assert!(name.len() <= NAME_BYTES, "{} bytes", name.len());
        assert!(name.ends_with(".jpg"), "{name}");
        assert!(name.starts_with("練習"), "{name}");
        let log = catalog::find("log").unwrap();
        let received = receive(log, &[file(&long, PNG)]).unwrap().unwrap();
        assert!(received.paths[0].is_file(), "the file is written");
    }

    #[test]
    fn a_file_that_is_not_an_image_or_a_pdf_is_refused() {
        let log = catalog::find("log").unwrap();
        let refused = receive(log, &[file("notes.txt", b"hello")]).err().unwrap();
        assert_eq!(refused, "notes.txt is not a PNG, JPEG, WebP, or PDF file, so nothing was saved");
        let stats = catalog::find("stats").unwrap();
        assert!(receive(stats, &[file("a.png", PNG)]).err().unwrap().contains("only log and correct"));
        let many: Vec<CallFile> = (0..=MOST_FILES).map(|_| file("a.png", PNG)).collect();
        assert!(receive(log, &many).err().unwrap().contains("at most 10 files"));
        let broken = CallFile { name: "a.png".into(), data: "not base64!".into() };
        assert!(receive(log, &[broken]).err().unwrap().contains("did not arrive as base64"));
        assert!(receive(log, &[]).unwrap().is_none());
    }

    #[test]
    fn the_chat_apps_file_objects_are_read_and_checked() {
        let mut inputs = serde_json::json!({
            "entry": "whiteboard from today",
            "photos": [{ "download_url": "https://files.example/1", "file_id": "file_1", "file_name": "board.jpg", "mime_type": "image/jpeg" }]
        })
        .as_object()
        .cloned()
        .unwrap();
        let offered = take_photos(&mut inputs).unwrap();
        assert_eq!(
            offered,
            vec![Offered {
                download_url: "https://files.example/1".into(),
                file_id: "file_1".into(),
                file_name: Some("board.jpg".into())
            }]
        );
        assert!(!inputs.contains_key("photos"), "the input is taken out");
        let mut plain = serde_json::json!({ "photos": [{ "download_url": "http://files.example/1", "file_id": "f" }] })
            .as_object()
            .cloned()
            .unwrap();
        assert!(take_photos(&mut plain).unwrap_err().contains("must use https://"));
        let mut none = serde_json::json!({ "entry": "x" }).as_object().cloned().unwrap();
        assert!(take_photos(&mut none).unwrap().is_empty());
    }

    #[test]
    fn only_a_hosted_log_or_correct_offers_photos() {
        let log = catalog::find("log").unwrap();
        assert!(catalog::input_schema(log, true)["properties"].get(PHOTOS).is_some());
        assert!(
            catalog::input_schema(log, false)["properties"].get(PHOTOS).is_none(),
            "an app on the computer names paths"
        );
        let stats = catalog::find("stats").unwrap();
        assert!(catalog::input_schema(stats, true)["properties"].get(PHOTOS).is_none());
        let schema = photos_schema();
        let item = &schema["items"]["properties"];
        for key in ["download_url", "file_id", "mime_type", "file_name"] {
            assert!(item.get(key).is_some(), "ChatGPT checks that the schema declares {key}");
        }
    }

    #[test]
    fn base64_round_trips() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", b"abcd", PNG] {
            assert_eq!(crate::protocol::base64_decode(&base64_encode(bytes)).unwrap(), bytes);
        }
    }
}
