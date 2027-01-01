//! The messages between a hosted connector and a linked computer (spec section
//! 15.2, D380).
//!
//! The computer keeps one WebSocket open to the host's `/v1/links` route. The
//! host sends each tool call for the record on the computer as a [`HostMessage`],
//! and the computer answers each with a [`ComputerMessage`]. Each message is one
//! JSON text frame. The host pings the link every 30 seconds, with a `ping`
//! message and a WebSocket ping frame, and the computer answers both, also
//! while a call runs. The computer runs the call with the same code as
//! `ath mcp serve`, with the chat app's approval on the host as the host sends
//! it, and never names a file on itself for a hosted call (D384). The host's
//! sign-in token never reaches the computer.
//!
//! Each computer names itself in its hello with its own link identity, which
//! `ath mcp link` makes fresh each time it runs (D407). The host keeps a
//! record's link for the computer that last ran `ath mcp link`: a hello from
//! `ath mcp link` takes the link, and a hello from `ath mcp link --run` links
//! only while the host's row names that computer. It never makes a row, so a
//! computer that finds none is refused until `ath mcp link` runs on it. `ath
//! mcp unlink` sends a `goodbye` as its first message instead of a hello. The
//! host never replaces a live link for a goodbye, and forgets the link only
//! when its row names the computer that says goodbye.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::handler::{Executed, ToolCall};
use super::settings::Access;

/// The version of these messages. A host refuses a computer that speaks another
/// one, with a message that asks the athlete to update `ath`.
pub const PROTOCOL: u32 = 1;

/// The WebSocket route on the host.
pub const ROUTE: &str = "/v1/links";

/// The host speaks another version of these messages: update `ath`.
pub const CLOSE_UPDATE: u16 = 4000;
/// The athlete unlinked this computer on the host's account page, or deleted
/// its record there. The host refuses it until the athlete chooses "Allow
/// again" there.
pub const CLOSE_UNLINKED: u16 = 4001;
/// The host refused the link, such as a computer that said no hello, a person
/// whose account on the host was deleted, or a hello from `ath mcp link --run`
/// for a record the host holds no link of for this computer.
pub const CLOSE_REFUSED: u16 = 4002;
/// Another connection holds the record's link: a newer connection of this
/// computer, or another computer that ran `ath mcp link` after this one. A
/// hello from `ath mcp link --run` on a computer whose link another computer
/// took is refused with it too.
pub const CLOSE_REPLACED: u16 = 4003;
/// The computer answered none of the host's last three pings. It links again.
pub const CLOSE_SILENT: u16 = 4004;
/// The host links no more computers for this person until one is unlinked.
pub const CLOSE_TOO_MANY: u16 = 4005;
/// The athlete removed this link with `ath mcp unlink`. The computer closes
/// its live link with it, and the host answers a [`ComputerMessage::Goodbye`]
/// with it, with a reason that says what the host did. The host forgets the
/// link when its row names this computer, and the computer may link again
/// later.
pub const CLOSE_GOODBYE: u16 = 4006;
/// The host is stopping (the WebSocket "going away" code). The computer links
/// again when the host is back.
pub const CLOSE_STOPPING: u16 = 1001;

/// What the host sends a linked computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostMessage {
    /// The host accepted the link.
    Welcome {
        protocol: u32,
        /// The host's software version.
        host_version: String,
    },
    /// Run one tool call. `access` is what the athlete approved for the chat app
    /// on the host.
    Call { id: String, call: Box<ToolCall>, access: Access },
    /// Check that the computer is still there.
    Ping,
}

/// What a linked computer sends the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ComputerMessage {
    /// The first message: who is linking, and with what.
    Hello {
        protocol: u32,
        /// The computer's `ath` version.
        ath_version: String,
        /// The record's database ID, so the host can tell a replaced file.
        database_id: Option<String>,
        /// This computer's link identity: a random ID that `ath mcp link`
        /// makes each time it runs and saves with the link settings. It names
        /// nothing about the computer. A hello without one counts as a
        /// computer with no identity: it links only while no computer with an
        /// identity holds the record's link, unless it comes from `ath mcp
        /// link`, and among such hellos the last connection wins.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        computer_id: Option<String>,
        /// True only for the check `ath mcp link` makes. The host then gives
        /// the record's link to this computer, and closes a link another
        /// computer holds with [`CLOSE_REPLACED`]. A hello from `ath mcp link
        /// --run` leaves it out.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_link: bool,
    },
    /// The first message of `ath mcp unlink`, in place of a hello: forget this
    /// computer's link of the record. It links nothing, and it never ends
    /// another computer's link. The host answers by closing with
    /// [`CLOSE_GOODBYE`] and a reason that says what it did.
    Goodbye {
        protocol: u32,
        /// The record's database ID.
        database_id: String,
        /// The link identity from this computer's link settings, as in the
        /// hello. A goodbye without one forgets a link only when the row names
        /// no computer and no computer is connected with the record.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        computer_id: Option<String>,
    },
    /// The answer to one call: what it produced, or why it was refused.
    Done { id: String, executed: Option<Box<Executed>>, refused: Option<String> },
    /// The answer to a ping.
    Pong,
}

/// The computer's answer to one host message. A call runs with the chat app's
/// approval narrowed by `limit`. `ath mcp link --run` passes full access, so a
/// linked computer applies the approval as the host sends it; tests pass a
/// narrower limit to check the narrowing.
pub fn answer(
    message: HostMessage,
    record: &Path,
    env: &BTreeMap<String, String>,
    limit: &Access,
) -> Option<ComputerMessage> {
    match message {
        HostMessage::Welcome { .. } => None,
        HostMessage::Ping => Some(ComputerMessage::Pong),
        HostMessage::Call { id, call, access } => {
            let effective = limit.narrow(&access);
            match super::local::execute(&call, record, env, &effective, true, None) {
                Ok(mut executed) => {
                    // The host shows the parsed result, never the printed one
                    // beside it, so the answer leaves it out and stays smaller.
                    if executed.value.is_some() {
                        executed.ran.stdout.clear();
                    }
                    Some(ComputerMessage::Done { id, executed: Some(Box::new(executed)), refused: None })
                }
                Err(refused) => Some(ComputerMessage::Done { id, executed: None, refused: Some(refused) }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Map;
    use crate::mcp::run::Mode;

    fn call(tool: &str, inputs: serde_json::Value) -> ToolCall {
        ToolCall {
            tool: tool.into(),
            inputs: inputs.as_object().cloned().unwrap_or_else(Map::new),
            mode: Mode::Run,
            confirmation: None,
            confirmed_list: None,
            agent: Some("claude".into()),
            agent_version: None,
            files: Vec::new(),
        }
    }

    #[test]
    fn messages_round_trip_as_tagged_json() {
        let message = HostMessage::Call {
            id: "1".into(),
            call: Box::new(call("stats", serde_json::json!({}))),
            access: Access::ReadOnly,
        };
        let text = serde_json::to_string(&message).unwrap();
        assert!(text.contains("\"type\":\"call\""), "{text}");
        assert_eq!(serde_json::from_str::<HostMessage>(&text).unwrap(), message);
        let hello = ComputerMessage::Hello {
            protocol: PROTOCOL,
            ath_version: "3.3.0".into(),
            database_id: None,
            computer_id: Some("0f1e2d3c4b5a69788796a5b4c3d2e1f0".into()),
            new_link: true,
        };
        assert_eq!(serde_json::from_str::<ComputerMessage>(&serde_json::to_string(&hello).unwrap()).unwrap(), hello);
        let goodbye =
            ComputerMessage::Goodbye { protocol: PROTOCOL, database_id: "a-database".into(), computer_id: None };
        let text = serde_json::to_string(&goodbye).unwrap();
        assert_eq!(text, r#"{"type":"goodbye","protocol":1,"database_id":"a-database"}"#);
        assert_eq!(serde_json::from_str::<ComputerMessage>(&text).unwrap(), goodbye);
    }

    /// A hello without the link identity, as another program may send one,
    /// is still read, as a computer with no identity and no new link.
    #[test]
    fn a_hello_without_an_identity_is_read() {
        let hello: ComputerMessage =
            serde_json::from_str(r#"{"type":"hello","protocol":1,"ath_version":"3.3.0","database_id":"a-database"}"#)
                .unwrap();
        let ComputerMessage::Hello { computer_id, new_link, .. } = hello else { panic!("a hello") };
        assert_eq!((computer_id, new_link), (None, false));
    }

    #[test]
    fn a_hosted_call_cannot_name_a_file_and_the_computers_limit_holds() {
        let env = BTreeMap::new();
        let record = Path::new("/nowhere/athlete.ath.sqlite");
        let import = call("import", serde_json::json!({ "path": "/Users/athlete/private.zip" }));
        let mut preview = import.clone();
        preview.mode = Mode::Preview;
        let Some(ComputerMessage::Done { refused, .. }) = answer(
            HostMessage::Call { id: "1".into(), call: Box::new(preview), access: Access::Full },
            record,
            &env,
            &Access::Full,
        ) else {
            panic!("a call gets an answer")
        };
        assert!(refused.unwrap().contains("hosted connector"));
        let log = call("log", serde_json::json!({ "entry": "sore quads 4/5" }));
        let Some(ComputerMessage::Done { refused, .. }) = answer(
            HostMessage::Call { id: "2".into(), call: Box::new(log), access: Access::Full },
            record,
            &env,
            &Access::ReadOnly,
        ) else {
            panic!("a call gets an answer")
        };
        assert!(refused.unwrap().contains("does not include log"), "the computer's read-only limit holds");
        let key = call("key_set", serde_json::json!({ "gateway": "vercel" }));
        let Some(ComputerMessage::Done { refused, .. }) = answer(
            HostMessage::Call { id: "3".into(), call: Box::new(key), access: Access::Full },
            record,
            &env,
            &Access::Full,
        ) else {
            panic!("a call gets an answer")
        };
        assert!(refused.unwrap().contains("hosted connector never starts"), "a host cannot start a secret prompt here");
        assert_eq!(answer(HostMessage::Ping, record, &env, &Access::Full), Some(ComputerMessage::Pong));
    }
}
