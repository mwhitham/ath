//! Photos sent in a chat (spec section 12.7): the host's half.
//!
//! A chat app such as ChatGPT passes the files the athlete uploaded as objects
//! with a download address. Before a hosted `log` or `correct` runs, the host
//! downloads each one and passes its bytes on, to the linked computer in the
//! call's `files`, or to the copy on this host, which attaches them through
//! its own write path.
//!
//! A download goes only to a public address: the host resolves the name itself
//! and connects only to the addresses it checked, so a name that resolves to a
//! loopback, private, link-local, or other non-public address is refused, after
//! each of at most 3 redirects too. Each download has a time limit, and the
//! host stops reading past [`MOST_BYTES`] for the files of one call. The log
//! never holds a download address or a file's bytes, and no message names one.

use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Duration;

use athleticstandard::mcp::files::{base64_encode, Offered, MOST_BYTES};
use athleticstandard::mcp::handler::CallFile;

/// How many redirects a download may follow.
pub const MOST_REDIRECTS: usize = 3;
/// How long one download may take, redirects included.
pub const DOWNLOAD_WAIT: Duration = Duration::from_secs(60);

const NOT_PUBLIC: &str =
    "a photo's address is not a public address on the internet, so the host did not download it, and nothing was saved";
const NOT_DOWNLOADED: &str = "the host could not download a photo from the chat app, so nothing was saved";

/// True for an address on the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_multicast()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (b == 18 || b == 19))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let segments = v6.segments();
            // NAT64 (64:ff9b::/96) reaches the IPv4 address in its last 32 bits.
            if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let [.., high, low] = segments;
                return is_public(IpAddr::V4(std::net::Ipv4Addr::from((u32::from(high) << 16) | u32::from(low))));
            }
            // Local NAT64 (64:ff9b:1::/48), IPv4-compatible (::/96), and the old
            // site-local range (fec0::/10) are not public.
            if segments[..3] == [0x64, 0xff9b, 1] || segments[..6] == [0; 6] || (segments[0] & 0xffc0) == 0xfec0 {
                return false;
            }
            let first = segments[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
                || first == 0x2001 && v6.segments()[1] == 0x0db8)
        }
    }
}

/// Resolves a name to its public addresses only. `allowed` is the one test
/// server that may be on this machine.
struct PublicOnly {
    allowed: Option<String>,
}

impl ureq::Resolver for PublicOnly {
    fn resolve(&self, netloc: &str) -> std::io::Result<Vec<SocketAddr>> {
        let found: Vec<SocketAddr> = netloc.to_socket_addrs()?.collect();
        if self.allowed.as_deref() == Some(netloc) {
            return Ok(found);
        }
        let public: Vec<SocketAddr> = found.into_iter().filter(|address| is_public(address.ip())).collect();
        if public.is_empty() {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, NOT_PUBLIC));
        }
        Ok(public)
    }
}

/// The address to connect to: HTTPS, except the test server, which serves
/// plain HTTP.
fn connect_to(address: &url::Url, test_server: Option<&str>) -> Result<String, String> {
    let authority =
        format!("{}:{}", address.host_str().unwrap_or_default(), address.port_or_known_default().unwrap_or(443));
    match address.scheme() {
        "https" if test_server == Some(authority.as_str()) => {
            let mut plain = address.clone();
            plain.set_scheme("http").map_err(|()| NOT_DOWNLOADED.to_string())?;
            Ok(plain.to_string())
        }
        "https" => Ok(address.to_string()),
        _ => Err("a photo's address must use https://, so nothing was saved".to_string()),
    }
}

/// Download one file, reading at most `room` bytes. Blocks.
fn download_one(agent: &ureq::Agent, start: &str, room: u64, test_server: Option<&str>) -> Result<Vec<u8>, String> {
    let mut address = url::Url::parse(start).map_err(|_| NOT_DOWNLOADED.to_string())?;
    for _ in 0..=MOST_REDIRECTS {
        let target = connect_to(&address, test_server)?;
        let response = match agent.get(&target).call() {
            Ok(response) => response,
            Err(ureq::Error::Status(status, response)) if (300..400).contains(&status) => response,
            Err(ureq::Error::Transport(transport)) => {
                let refused = transport.to_string().contains(NOT_PUBLIC);
                return Err(if refused { NOT_PUBLIC } else { NOT_DOWNLOADED }.to_string());
            }
            Err(_) => return Err(NOT_DOWNLOADED.to_string()),
        };
        if (300..400).contains(&response.status()) {
            let location = response.header("location").ok_or_else(|| NOT_DOWNLOADED.to_string())?;
            address = address.join(location).map_err(|_| NOT_DOWNLOADED.to_string())?;
            continue;
        }
        let mut bytes = Vec::new();
        response.into_reader().take(room + 1).read_to_end(&mut bytes).map_err(|_| NOT_DOWNLOADED.to_string())?;
        if bytes.len() as u64 > room {
            return Err(format!(
                "the photos hold more than {} MiB together, so nothing was saved",
                MOST_BYTES / (1024 * 1024)
            ));
        }
        return Ok(bytes);
    }
    Err(format!("a photo's address redirected more than {MOST_REDIRECTS} times, so nothing was saved"))
}

/// Download every file a chat app offered, as the files of one call. Each is
/// named by its `file_name`, or else its `file_id`. Blocks.
pub fn download(offered: &[Offered], test_server: Option<&str>) -> Result<Vec<CallFile>, String> {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(DOWNLOAD_WAIT)
        .resolver(PublicOnly { allowed: test_server.map(str::to_string) })
        .build();
    let mut room = MOST_BYTES;
    let mut files = Vec::new();
    for file in offered {
        let bytes = download_one(&agent, &file.download_url, room, test_server)?;
        room -= bytes.len() as u64;
        if athleticstandard::files::attachments::sniff_media_type(&bytes).is_none() {
            return Err("a photo is not a PNG, JPEG, WebP, or PDF file, so nothing was saved".to_string());
        }
        let name =
            file.file_name.clone().filter(|name| !name.trim().is_empty()).unwrap_or_else(|| file.file_id.clone());
        files.push(CallFile { name, data: base64_encode(&bytes) });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_are_public() {
        for private in [
            "64:ff9b::7f00:1",
            "64:ff9b::a00:1",
            "64:ff9b:1::1",
            "::7f00:1",
            "fec0::1",
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
        for public in ["93.184.216.34", "1.1.1.1", "2606:4700:4700::1111", "64:ff9b::5db8:d822"] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
    }
}
