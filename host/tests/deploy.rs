//! The Docker Compose example in host/deploy/ agrees with the host, and the page
//! that shows it, docs/developers/host/run-with-docker.mdx, shows its files as
//! they are.

use std::path::{Path, PathBuf};

use ath_host::config::{Config, StorageConfig};

const IMAGE: &str = "ghcr.io/mwhitham/ath-host";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

/// The settings are a valid configuration for a host in the image: it listens
/// where Caddy reaches it and keeps records in the image's volume.
#[test]
fn the_example_settings_suit_the_image() {
    let config = Config::read(&root().join("host/deploy/ath-host.json")).unwrap();
    assert_eq!(config.listen, "0.0.0.0:8080");
    // The file names the image's volume. Read on Windows, a path with no drive
    // gains one, so the file's own value is checked there.
    let written: serde_json::Value = serde_json::from_str(&read("host/deploy/ath-host.json")).unwrap();
    assert_eq!(written["data_directory"], "/data");
    if cfg!(unix) {
        assert_eq!(config.data_directory, Path::new("/data"));
    }
    assert!(matches!(config.storage, StorageConfig::Directory));
    assert_eq!(config.sign_in.audience, config.public_url);
    let caddy = read("host/deploy/Caddyfile");
    let address = config.public_url.strip_prefix("https://").unwrap();
    assert!(
        caddy.contains(&format!("\n{address} {{\n\treverse_proxy ath-host:8080\n}}")),
        "Caddyfile serves {address}"
    );
}

/// The example and the page run the image of this version, so a new version
/// cannot leave them on an older release. Only the tag `latest` may stand for it.
#[test]
fn the_example_and_the_page_name_this_version() {
    let expected = format!("{IMAGE}:{}", ath_host::version());
    let latest = format!("{IMAGE}:latest");
    let compose = read("host/deploy/docker-compose.yml");
    assert!(compose.contains(&format!("    image: {expected}\n")), "docker-compose.yml runs {expected}");
    for path in ["host/deploy/docker-compose.yml", "host/deploy/README.md", "docs/developers/host/run-with-docker.mdx"]
    {
        let text = read(path);
        let mut named = 0;
        for (index, _) in text.match_indices(&format!("{IMAGE}:")) {
            let rest = &text[index..];
            let tag_ends = |tag: &str| {
                rest.starts_with(tag) && !rest[tag.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '.')
            };
            assert!(tag_ends(&expected) || tag_ends(&latest), "{path} names {}", rest.lines().next().unwrap());
            named += 1;
        }
        assert!(named > 0, "{path} names the image");
    }
}

/// The health check asks for `/v1/health`, which the host serves without a
/// sign-in (spec section 15.4).
#[test]
fn the_health_check_asks_for_health() {
    let compose = read("host/deploy/docker-compose.yml");
    assert!(compose.contains("'GET /v1/health HTTP/1.0\\r\\n\\r\\n'"));
    let route = ath_host::operations::routes()
        .into_iter()
        .find(|route| route.operation.path == "/v1/health")
        .expect("the host serves /v1/health");
    assert_eq!(route.operation.method, "GET");
    assert_eq!(route.operation.who, ath_host::operations::Who::Anyone);
}

/// Each file the page shows, in a code block titled with its name, is the file
/// in host/deploy/, with the page's indentation removed.
#[test]
fn the_page_shows_the_example_files_as_they_are() {
    let page = read("docs/developers/host/run-with-docker.mdx");
    for (title, path) in [
        ("yaml docker-compose.yml", "host/deploy/docker-compose.yml"),
        ("text Caddyfile", "host/deploy/Caddyfile"),
        ("json ath-host.json", "host/deploy/ath-host.json"),
    ] {
        let opening = format!("```{title}\n");
        let start = page.find(&opening).unwrap_or_else(|| panic!("the page shows {path}")) + opening.len();
        let indent = page[..start - opening.len()].rsplit('\n').next().unwrap().len();
        let mut shown = String::new();
        for line in page[start..].lines() {
            if line.trim() == "```" {
                break;
            }
            shown.push_str(line.get(indent..).unwrap_or(""));
            shown.push('\n');
        }
        assert_eq!(shown, read(path), "the page shows {path} as it is");
    }
}

/// The image starts with `serve` and names no settings. The host then reads
/// the settings file where the example mounts it, and its usage names that
/// file. So a container set up for an image before 3.3.0, which started with
/// `serve --config /config/ath-host.json`, still starts.
#[test]
fn the_image_reads_the_settings_where_the_example_mounts_them() {
    let dockerfile = read("host/Dockerfile");
    assert!(dockerfile.contains("\nENTRYPOINT [\"ath-host\"]\n"), "the image runs ath-host");
    assert!(dockerfile.contains("\nCMD [\"serve\"]\n"), "the image starts with serve alone");
    assert!(dockerfile.contains("mkdir -p /data /config"), "the image has the settings folder");
    let compose = read("host/deploy/docker-compose.yml");
    assert!(compose.contains("      - ./ath-host.json:/config/ath-host.json:ro\n"), "the example mounts the settings");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ath-host"))
        .env_remove(ath_host::config::SETTINGS_VARIABLE)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let usage = String::from_utf8(output.stderr).unwrap();
    assert!(usage.contains("With neither, it reads the file /config/ath-host.json if it is there."), "{usage}");
}
