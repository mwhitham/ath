//! The errors the API returns. Every error is JSON with a stable code (spec section
//! 6.5). A request about an athlete the caller has no relation to gets the same
//! `not_found` answer as a request about an athlete that does not exist.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

pub type ApiResult<T> = std::result::Result<T, ApiError>;

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> ApiError {
        ApiError { status, code, message: message.into() }
    }

    pub fn sign_in_required(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::UNAUTHORIZED, "sign_in_required", message)
    }

    pub fn permission_denied(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::FORBIDDEN, "permission_denied", message)
    }

    /// The athlete disconnected the app this token was issued to (D270).
    pub fn app_disconnected() -> ApiError {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "app_disconnected",
            "The athlete disconnected this app from this record. Connect it again from another app the athlete uses",
        )
    }

    /// The owner's app reads only what the athlete approved, so it cannot use a
    /// route that needs the whole record (D343).
    pub fn app_limited() -> ApiError {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "app_limited",
            "This app reads only what the athlete approved for it. The athlete can make it a main app from a main app",
        )
    }

    /// A guardian decides who can see this record until the athlete reaches the
    /// host's age of control (D346).
    pub fn guardian_control(control_passes_on: &str) -> ApiError {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "guardian_control",
            format!(
                "A guardian decides who can see this record until {control_passes_on}. Ask your guardian to make this change"
            ),
        )
    }

    /// A host that takes people by invitation only, and a person it does not
    /// know (`open_enrollment` false).
    pub fn invitation_needed() -> ApiError {
        ApiError::permission_denied("This host needs an invitation to create a record")
    }

    pub fn not_found() -> ApiError {
        ApiError::new(StatusCode::NOT_FOUND, "not_found", "There is no such resource, or it is not shared with you")
    }

    pub fn stale(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::CONFLICT, "stale", message)
    }

    pub fn request_conflict() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "request_conflict",
            "This Idempotency-Key was already used for a different request",
        )
    }

    pub fn moving() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "host_moving",
            "This record is moving to another host and accepts no changes",
        )
    }

    pub fn limit(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "limit_reached", message)
    }

    pub fn invalid(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::BAD_REQUEST, "invalid", message)
    }

    pub fn refused(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "refused", message)
    }

    /// An error whose details stay in the host's own log. The response names no
    /// file path, credential, or record value.
    pub fn internal(context: &str, error: impl std::fmt::Display) -> ApiError {
        log(context, error);
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", "The host could not finish this request")
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}): {}", self.code, self.status.as_u16(), self.message)
    }
}

impl std::error::Error for ApiError {}

impl From<athleticstandard::Error> for ApiError {
    fn from(error: athleticstandard::Error) -> ApiError {
        match error.code() {
            "invalid" => ApiError::invalid(error.to_string()),
            "not_found" => ApiError::not_found(),
            "stale" => ApiError::stale(error.to_string()),
            "refused" => ApiError::refused(error.to_string()),
            _ => ApiError::internal("library", error),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = serde_json::json!({ "error": { "code": self.code, "message": self.message } });
        (self.status, Json(body)).into_response()
    }
}

/// Write one line to the host's log. The error's text keeps no file path, web
/// address (such as a signed storage address), record ID, token, or quoted
/// value (spec section 15.4).
pub fn log(context: &str, error: impl std::fmt::Display) {
    eprintln!("ath-host: {context}: {}", scrub(&error.to_string()));
}

/// Text for the host's log, with what may not be logged replaced by a word in
/// angle brackets.
pub fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut quoted: Option<char> = None;
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            out.push_str(&scrub_word(word));
            word.clear();
        }
    };
    for character in text.chars() {
        match quoted {
            Some(close) if character == close => {
                out.push_str("<value>");
                out.push(close);
                quoted = None;
            }
            Some(_) => {}
            None if matches!(character, '"' | '\'' | '`') => {
                flush(&mut word, &mut out);
                out.push(character);
                quoted = Some(character);
            }
            None if character.is_whitespace() => {
                flush(&mut word, &mut out);
                out.push(character);
            }
            None => word.push(character),
        }
    }
    if quoted.is_some() {
        out.push_str("<value>");
    }
    flush(&mut word, &mut out);
    out
}

fn scrub_word(word: &str) -> String {
    let edge = |c: char| matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | ':' | '.');
    let core = word.trim_matches(edge);
    if core.is_empty() {
        return word.to_string();
    }
    let start = word.find(core).unwrap_or(0);
    let (before, after) = (&word[..start], &word[start + core.len()..]);
    let replaced = if core.contains("://") {
        "<address>"
    } else if core.starts_with('/') || core.starts_with('~') || core.get(1..3) == Some(":\\") {
        "<path>"
    } else if is_record_id(core) {
        "<id>"
    } else if core.len() > 40 && core.split('.').count() == 3 {
        "<token>"
    } else {
        return word.to_string();
    };
    format!("{before}{replaced}{after}")
}

/// A record ID: 36 characters of hex digits and hyphens in the 8-4-4-4-12
/// form.
fn is_record_id(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
        && parts.iter().all(|part| part.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_keeps_no_path_address_id_token_or_value() {
        let text = "opening /srv/ath/athletes/ath_1/athlete.ath.sqlite: unable to open (os error 13)";
        assert_eq!(scrub(text), "opening <path>: unable to open (os error 13)");
        let signed = "GET https://bucket.example/a?X-Amz-Signature=abc failed: status 500";
        assert_eq!(scrub(signed), "GET <address> failed: status 500");
        assert_eq!(
            scrub("current record not found: 01890f3e-e7d3-7cc0-88c8-000000000003"),
            "current record not found: <id>"
        );
        assert_eq!(scrub("invalid value 'sore quads 4/5' for entry"), "invalid value '<value>' for entry");
        let token = format!("token {}.{}.{}", "a".repeat(20), "b".repeat(30), "c".repeat(20));
        assert_eq!(scrub(&token), "token <token>");
        assert_eq!(
            scrub("athlete ath_34ed40ad957f4577a74aefc686888761 is moving"),
            "athlete ath_34ed40ad957f4577a74aefc686888761 is moving"
        );
    }
}
