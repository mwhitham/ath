//! `ath-host check-sign-in`: read the sign-in provider's published settings and
//! say in plain English what Claude or ChatGPT would refuse (spec section
//! 15.1). WorkOS AuthKit is the documented provider (D381); another OpenID
//! provider works when it has the same parts.

use std::time::Duration;

use serde_json::Value;

use crate::config::Config;

/// One line of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// False for something a chat app would refuse.
    pub ok: bool,
    pub text: String,
}

fn ok(text: impl Into<String>) -> Finding {
    Finding { ok: true, text: text.into() }
}

fn problem(text: impl Into<String>) -> Finding {
    Finding { ok: false, text: text.into() }
}

/// Where a provider publishes its settings: the OpenID Connect address, and the
/// OAuth address (RFC 8414) with and without the issuer's path.
pub fn metadata_addresses(issuer: &str) -> Vec<String> {
    let base = issuer.trim_end_matches('/');
    let mut addresses = vec![format!("{base}/.well-known/openid-configuration")];
    if let Ok(url) = url::Url::parse(base) {
        let path = url.path().trim_end_matches('/');
        if !path.is_empty() {
            let mut root = url.clone();
            root.set_path(&format!("/.well-known/oauth-authorization-server{path}"));
            addresses.push(root.to_string());
        }
    }
    addresses.push(format!("{base}/.well-known/oauth-authorization-server"));
    addresses.dedup();
    addresses
}

/// The provider's published settings: the first address that answers with
/// settings, and the settings. This blocks, so async code runs it on a blocking
/// thread.
pub fn fetch_metadata(issuer: &str) -> Result<(String, Value), String> {
    let mut tried = Vec::new();
    for address in metadata_addresses(issuer) {
        match ureq::get(&address).timeout(Duration::from_secs(10)).call() {
            Ok(response) => match response.into_json::<Value>() {
                Ok(settings) if settings.is_object() => return Ok((address, settings)),
                _ => tried.push(format!("{address} answered with something other than settings")),
            },
            Err(error) => tried.push(format!("{address}: {error}")),
        }
    }
    Err(format!("the provider published no settings at {}", tried.join("; ")))
}

fn names(settings: &Value, key: &str) -> Vec<String> {
    settings[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// What a chat app would refuse in these settings, read from `address`.
pub fn review(config: &Config, address: &str, settings: &Value) -> Vec<Finding> {
    let mut findings = vec![ok(format!("The provider publishes its settings at {address}."))];
    let issuer = &config.sign_in.issuer;
    findings.push(match settings["issuer"].as_str() {
        Some(published) if published == issuer => ok(format!("The provider names itself {issuer}, as the host does.")),
        Some(published) => problem(format!(
            "The provider names itself {published}, but the host's sign_in issuer is {issuer}. Claude and ChatGPT refuse a provider whose name differs from the address they found it at, and the host refuses its tokens. Make them the same, including any final slash."
        )),
        None => problem("The settings name no issuer, so chat apps cannot check that they reached the right provider."),
    });
    if names(settings, "code_challenge_methods_supported").iter().any(|method| method == "S256") {
        findings.push(ok("PKCE with S256 is supported."));
    } else {
        findings.push(problem(
            "The settings do not list S256 in code_challenge_methods_supported. Claude and ChatGPT refuse a provider without PKCE with S256, a one-time secret that protects each sign-in.",
        ));
    }
    if settings["authorization_response_iss_parameter_supported"] == Value::Bool(true) {
        findings.push(ok("The provider names itself in each sign-in reply."));
    } else {
        findings.push(problem(
            "The settings do not set authorization_response_iss_parameter_supported to true, so the provider does not name itself in each sign-in reply. Chat apps that check this refuse the reply, because without it a reply from another provider could be mistaken for this one.",
        ));
    }
    let documents = settings["client_id_metadata_document_supported"] == Value::Bool(true);
    let registration = settings["registration_endpoint"].as_str().is_some_and(|endpoint| !endpoint.is_empty());
    if documents {
        findings.push(ok("Chat apps can register with a client ID metadata document, as Claude does."));
    } else {
        findings.push(problem(
            "The settings do not set client_id_metadata_document_supported to true. Claude registers with a client ID metadata document, a page that describes the app at its own address. In WorkOS, turn on Client ID Metadata Documents.",
        ));
    }
    if registration {
        findings.push(ok("Chat apps can register themselves with dynamic registration, as ChatGPT does."));
    } else {
        findings.push(problem(
            "The settings name no registration_endpoint, so chat apps cannot register themselves with dynamic registration. ChatGPT and older apps need it. In WorkOS, turn on Dynamic Client Registration.",
        ));
    }
    let methods = names(settings, "token_endpoint_auth_methods_supported");
    if !methods.is_empty() && !methods.iter().any(|method| method == "none") {
        findings.push(problem(
            "The settings do not list none in token_endpoint_auth_methods_supported. Chat apps that register themselves are public apps with no secret, so the provider must accept them.",
        ));
    }
    let grants = names(settings, "grant_types_supported");
    if !grants.is_empty()
        && !(grants.iter().any(|grant| grant == "authorization_code")
            && grants.iter().any(|grant| grant == "refresh_token"))
    {
        findings.push(problem(
            "The settings do not list both authorization_code and refresh_token in grant_types_supported. Chat apps sign in with a code and stay signed in with a refresh token.",
        ));
    }
    match &config.connector {
        None => findings.push(problem(
            "The host's configuration has no connector, so the host serves no /mcp address. Add the connector settings.",
        )),
        Some(connector) => {
            let resource = config.connector_resource();
            findings.push(ok(format!(
                "The host names {resource} as the connector's resource. Register it with the provider, so a chat app's token names it as its audience. In WorkOS, add it as a Resource Indicator."
            )));
            let published = names(settings, "scopes_supported");
            let missing: Vec<&String> =
                connector.scopes.iter().filter(|scope| !published.is_empty() && !published.contains(scope)).collect();
            if !missing.is_empty() {
                findings.push(problem(format!(
                    "The provider does not list these scopes, which the host asks chat apps to request: {}.",
                    missing.iter().map(|scope| scope.as_str()).collect::<Vec<_>>().join(", ")
                )));
            }
        }
    }
    findings
}

/// Read the provider's settings and review them.
pub fn check_sign_in(config: &Config) -> Vec<Finding> {
    match fetch_metadata(&config.sign_in.issuer) {
        Ok((address, settings)) => review(config, &address, &settings),
        Err(error) => vec![problem(format!(
            "The host could not read the provider's settings: {error}. Check the sign_in issuer."
        ))],
    }
}

/// The report as text: one line for each finding, then a summary.
pub fn render(findings: &[Finding]) -> String {
    let mut lines: Vec<String> = findings
        .iter()
        .map(|finding| format!("{}  {}", if finding.ok { "ok     " } else { "problem" }, finding.text))
        .collect();
    let problems = findings.iter().filter(|finding| !finding.ok).count();
    lines.push(match problems {
        0 => "Claude and ChatGPT can sign in through this provider.".to_string(),
        1 => "1 problem: fix it before you add the connector to Claude or ChatGPT.".to_string(),
        count => format!("{count} problems: fix them before you add the connector to Claude or ChatGPT."),
    });
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oauth_address_puts_the_well_known_part_before_the_path() {
        assert_eq!(
            metadata_addresses("https://sign-in.example/tenant/"),
            [
                "https://sign-in.example/tenant/.well-known/openid-configuration",
                "https://sign-in.example/.well-known/oauth-authorization-server/tenant",
                "https://sign-in.example/tenant/.well-known/oauth-authorization-server",
            ]
        );
        assert_eq!(metadata_addresses("https://sign-in.example").len(), 2);
    }
}
