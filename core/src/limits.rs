//! Limits on what a live provider connection reads.
//!
//! The native program lists every limit on untrusted input in
//! `src/input_policy.rs`. These few are kept here instead, because the
//! provider connection crate (`connect/`) reads them too and does not depend
//! on the native program. `src/input_policy.rs` repeats them by name, so a
//! reviewer still finds every limit in one place.

/// Bytes of one provider API response read whole into memory: 10 MiB, the
/// limit the 2.1.0 HTTP client applied when it read a response as text.
pub const MAX_PULL_RESPONSE_BYTES: u64 = 10 * 1024 * 1024;

/// Bytes of one file a provider connection downloads, such as a Garmin
/// activity's FIT file in its zip: 64 MiB.
pub const MAX_PULL_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Seconds a provider connection waits to connect to a provider.
pub const PULL_CONNECT_TIMEOUT_SECONDS: u64 = 30;

/// Seconds a provider connection waits for one response to arrive in full.
pub const PULL_READ_TIMEOUT_SECONDS: u64 = 120;
