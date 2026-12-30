//! The API description of host API version 1, generated from the operation table and
//! the body shapes (D266). `host/tests/generated.rs` compares it with the committed
//! copy, and `ATH_WRITE_GENERATED=1 cargo test --test generated` rewrites it.
//!
//! The docs site's copy is [`bundled`]: the same description with the record schemas
//! it points at copied in, because the site follows only references inside one file
//! (D365). That copy also labels each tag's menu group and leaves out decision numbers.

use std::collections::{BTreeMap, BTreeSet};

use athleticstandard::model::json_schema::{self, Components};
use athleticstandard::model::package::{self, ATHLETIC_STANDARD_VERSION};
use athleticstandard::model::record_id;
use athleticstandard::model::schema::SchemaRef;
use serde_json::{json, Map, Value};

use crate::operations::{routes, Body, Key, Operation, Who};
use crate::shapes;

/// Where the description of this version is committed, relative to the
/// repository: beside the version's record schemas (D324). A released copy,
/// such as `schema/host-api/1/openapi.json` from 2.1.3, never changes.
pub fn generated_path() -> String {
    format!("schema/{ATHLETIC_STANDARD_VERSION}/host-api.json")
}

const PREFIX: &str = "#/components/schemas/";

const MEDIA_FILES: &[&str] = &["image/png", "image/jpeg", "image/webp", "application/pdf"];

/// The description as JSON text, ending with a newline.
pub fn generate() -> String {
    let mut text = athleticstandard::json::to_pretty(&description());
    text.push('\n');
    text
}

/// The description as a JSON value (OpenAPI 3.1).
pub fn description() -> Value {
    let named = shapes::named();
    let external = shapes::external();
    let mut components = Components::new(PREFIX);
    for (name, schema) in &named {
        components.name(schema, name);
    }
    for (name, schema, _) in &external {
        components.name(schema, name);
    }

    let mut paths = Map::new();
    for route in routes() {
        let operation = &route.operation;
        let entry = paths.entry(operation.path.to_string()).or_insert_with(|| Value::Object(Map::new()));
        entry
            .as_object_mut()
            .expect("a path item")
            .insert(operation.method.to_ascii_lowercase(), operation_object(operation, &named, &mut components));
    }

    let mut schemas = Map::new();
    for (name, schema) in &named {
        schemas.insert(name.to_string(), components.write(schema));
    }
    for (name, _, body) in &external {
        schemas.insert(name.to_string(), body.clone());
    }
    for (name, body) in components.shared() {
        schemas.insert(name, body);
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Athletic Standard host API",
            "version": "1",
            "summary": "Read and write Athletic Standard records on an ath-host, within the athlete's grants.",
            "description": "Generated from the Rust definitions in `host/src/operations.rs` and `host/src/shapes.rs` (D266). Do not edit by hand. The guide for this API is https://ath.fit/docs/developers/host/how-apps-use-a-host. Every error answer is JSON with a stable code (`Error`). Records and revisions use the published package schemas of the record format version the host reports in `/v1/capabilities`.",
            "license": { "name": "MIT", "identifier": "MIT" }
        },
        "jsonSchemaDialect": "https://json-schema.org/draft/2020-12/schema",
        "tags": tags(false),
        "security": [{ "bearer": [] }],
        "paths": paths,
        "components": {
            "schemas": schemas,
            "parameters": {
                "IdempotencyKey": idempotency_key(false),
                "IdempotencyKeyRequired": idempotency_key(true),
            },
            "responses": error_responses(),
            "securitySchemes": {
                "bearer": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "An OAuth access token from the host's OpenID Connect provider (D260). The token must name the app it was issued to in `azp` or `client_id`. `/.well-known/oauth-protected-resource` names the provider."
                }
            }
        }
    })
}

/// One group of operations: the tag name that operations and page addresses use, the
/// label the docs site shows for the group, and what the group is for.
pub struct Tag {
    pub name: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

/// Every tag, in the order the description lists them. Each operation's tag is one
/// of these.
pub const TAGS: &[Tag] = &[
    Tag {
        name: "discovery",
        label: "Discovery",
        description: "Find the host's sign-in provider, what the host supports, and who is signed in. An app calls these first.",
    },
    Tag {
        name: "athletes",
        label: "Athletes",
        description: "Create and list the records the caller owns. Each record holds one athlete's training and recovery data.",
    },
    Tag {
        name: "records",
        label: "Records",
        description: "Read and write the owner's own record: single records and their history, packages, staged writes, and attachments. Every write goes through the Athletic Standard library, which checks it first.",
    },
    Tag {
        name: "grants",
        label: "Grants",
        description: "Share a record with coaches and services, and invite guardians (D262). A grant is the athlete's permission for one coach or service to see or add chosen data categories. The athlete offers each grant and can revoke it at any time.",
    },
    Tag {
        name: "apps",
        label: "Apps",
        description: "Manage the apps the owner uses with a record (D270). The owner approves what each app may see, marks main apps, which get the whole record, and can disconnect any app.",
    },
    Tag {
        name: "shared",
        label: "Shared records",
        description: "Read and add data as the owner, a coach, an app, or a service. The host filters every answer, so each caller gets only the data categories they were allowed (D340).",
    },
    Tag {
        name: "coaching",
        label: "Coaching",
        description: "Read and add what a coach's grant allows: workouts, injury and illness reports, the training setup, programming, and notes.",
    },
    Tag {
        name: "connector",
        label: "Connector",
        description: "The hosted MCP connector for chat apps such as Claude and ChatGPT, and the WebSocket a linked computer keeps open (D380, D381). A chat app's token has the `/mcp` address as its audience. The record answers from the athlete's computer while it is linked, or else from the copy on this host.",
    },
    Tag {
        name: "account",
        label: "Account pages",
        description: "The host's own pages for a person in a browser: sign-in, the approval and consent page for a chat app, and the account page. They keep a short session in a cookie, protect every form with a token, run no script, and show problems as a page.",
    },
    Tag {
        name: "moves",
        label: "Moves",
        description: "Move a record to another host. Only one host accepts writes at each step, so no change is lost (D267).",
    },
];

/// The tags list. The docs site's copy also gives each tag its label, in the
/// `x-group` field that Mintlify shows as the group's name in the menu. The label does
/// not change a page's address, which uses the tag name.
fn tags(labels: bool) -> Value {
    let tags = TAGS
        .iter()
        .map(|tag| match labels {
            true => json!({ "name": tag.name, "x-group": tag.label, "description": tag.description }),
            false => json!({ "name": tag.name, "description": tag.description }),
        })
        .collect();
    Value::Array(tags)
}

fn idempotency_key(required: bool) -> Value {
    json!({
        "name": "Idempotency-Key",
        "in": "header",
        "required": required,
        "description": "1 to 200 characters. Send the same key when you repeat a request. A repeat with the same key, method, path, and body gets the first answer; the same key with another request gets `409 request_conflict` (D261).",
        "schema": { "type": "string", "minLength": 1, "maxLength": 200 }
    })
}

const ERRORS: &[(&str, &str)] = &[
    ("400", "`invalid`: the request is malformed, or a body does not match its shape."),
    ("401", "`sign_in_required`: no token, or a token the host refuses. The answer has a `WWW-Authenticate` header naming the protected-resource metadata."),
    ("403", "`permission_denied`: the route or permission is not the caller's, or the person deleted their account on this host and has not signed in on the host's own pages since. `app_disconnected`: the owner disconnected this app from the record."),
    ("404", "`not_found`: no such resource, or nothing the caller may see. An unknown record and one that is not shared get the same answer."),
    ("409", "`stale`, `request_conflict`, or `host_moving`."),
    ("413", "`limit_reached`: the body is larger than the host allows."),
    ("422", "`refused`: the library refused the change."),
    ("429", "`rate_limited`: the person or the address made more requests, or sent more bytes, than the host takes in a minute. `Retry-After` says how many seconds to wait."),
    ("500", "`internal`: the host could not finish. Details stay in the host's log."),
];

fn error_responses() -> Value {
    let mut responses = Map::new();
    for (status, description) in ERRORS {
        responses.insert(
            format!("Error{status}"),
            json!({
                "description": description,
                "content": { "application/json": { "schema": { "$ref": format!("{PREFIX}Error") } } }
            }),
        );
    }
    Value::Object(responses)
}

fn shape_name(schema: SchemaRef, named: &[(&'static str, SchemaRef)]) -> &'static str {
    named
        .iter()
        .find(|(_, known)| std::ptr::eq(*known, schema))
        .map(|(name, _)| *name)
        .expect("every request and response body has a name in shapes::named()")
}

fn operation_object(operation: &Operation, named: &[(&'static str, SchemaRef)], components: &mut Components) -> Value {
    let mut out = Map::new();
    out.insert("operationId".into(), operation.id.into());
    out.insert("tags".into(), json!([operation.tag]));
    out.insert("summary".into(), operation.summary.into());
    out.insert("description".into(), format!("{}\n\n{}", operation.description, who(operation.who)).into());
    if matches!(operation.who, Who::Anyone | Who::CodeHolder | Who::Page) {
        out.insert("security".into(), json!([]));
    }

    let mut parameters = Vec::new();
    for name in path_parameters(operation.path) {
        parameters.push(json!({
            "name": name,
            "in": "path",
            "required": true,
            "schema": path_schema(name, components),
        }));
    }
    for query in operation.query {
        parameters.push(json!({
            "name": query.name,
            "in": "query",
            "required": query.required,
            "description": query.description,
            "schema": components.use_of((query.schema)()),
        }));
    }
    match operation.key {
        Key::Required => parameters.push(json!({ "$ref": "#/components/parameters/IdempotencyKeyRequired" })),
        Key::Optional => parameters.push(json!({ "$ref": "#/components/parameters/IdempotencyKey" })),
        Key::None | Key::NotRemembered => {}
    }
    if operation.key == Key::NotRemembered {
        out.insert(
            "x-athleticstandard-repeat".into(),
            "Not answered from memory: the answer carries a one-time code that the host stores only as a hash. The description says what a repeat does.".into(),
        );
    }
    if !parameters.is_empty() {
        out.insert("parameters".into(), Value::Array(parameters));
    }

    let request = operation.request;
    match request {
        Body::Empty => {}
        Body::Json { schema, required } => {
            out.insert(
                "requestBody".into(),
                json!({
                    "required": required,
                    "content": { "application/json": { "schema": { "$ref": format!("{PREFIX}{}", shape_name(schema(), named)) } } }
                }),
            );
        }
        Body::Zip => {
            out.insert(
                "requestBody".into(),
                json!({
                    "required": true,
                    "description": "A zip of a complete package folder: the files `ath export` writes, at the root of the zip.",
                    "content": { "application/zip": {} }
                }),
            );
        }
        Body::File => {
            let mut content = Map::new();
            for media in MEDIA_FILES {
                content.insert(media.to_string(), json!({}));
            }
            out.insert(
                "requestBody".into(),
                json!({ "required": true, "description": "The file's bytes. Other file types get `422 refused`.", "content": content }),
            );
        }
        Body::Mcp => {
            out.insert(
                "requestBody".into(),
                json!({
                    "required": true,
                    "description": "One JSON-RPC message of the Model Context Protocol. MCP's own specification gives its shape.",
                    "content": { "application/json": { "schema": { "type": "object" } } }
                }),
            );
        }
        Body::Form { schema } => {
            out.insert(
                "requestBody".into(),
                json!({
                    "required": true,
                    "description": "An HTML form from the host's own page.",
                    "content": { "application/x-www-form-urlencoded": { "schema": { "$ref": format!("{PREFIX}{}", shape_name(schema(), named)) } } }
                }),
            );
        }
        Body::Html | Body::WebSocket | Body::Redirect => {}
    }

    let mut responses = Map::new();
    responses.insert(operation.status.to_string(), success(operation, named));
    for status in error_statuses(operation) {
        responses.insert(status.to_string(), json!({ "$ref": format!("#/components/responses/Error{status}") }));
    }
    out.insert("responses".into(), Value::Object(responses));
    Value::Object(out)
}

fn success(operation: &Operation, named: &[(&'static str, SchemaRef)]) -> Value {
    match operation.response {
        Body::Json { schema, .. } => json!({
            "description": "Success.",
            "content": { "application/json": { "schema": { "$ref": format!("{PREFIX}{}", shape_name(schema(), named)) } } }
        }),
        Body::Zip => json!({
            "description": "The complete package as a zip.",
            "headers": {
                "x-manifest-digest": {
                    "description": "The SHA-256 of the package's `export-manifest.json`, as 64 lowercase hexadecimal digits.",
                    "schema": { "type": "string" }
                }
            },
            "content": { "application/zip": {} }
        }),
        Body::File => {
            let mut content = Map::new();
            for media in MEDIA_FILES {
                content.insert(media.to_string(), json!({}));
            }
            json!({ "description": "The file's bytes, with its media type.", "content": content })
        }
        Body::Empty => json!({ "description": "Success." }),
        Body::Mcp => json!({
            "description": "The answer: one JSON-RPC message, or an event stream of them.",
            "content": { "application/json": { "schema": { "type": "object" } }, "text/event-stream": {} }
        }),
        Body::Html => json!({ "description": "A page.", "content": { "text/html": {} } }),
        Body::WebSocket => json!({ "description": "The WebSocket is open. Each message is one JSON text frame." }),
        Body::Redirect => json!({
            "description": "Go to another page.",
            "headers": { "Location": { "description": "The page to go to.", "schema": { "type": "string" } } }
        }),
        Body::Form { .. } => unreachable!("a form is a request body"),
    }
}

/// The error statuses an operation can answer with. The host's pages show
/// their problems as a page, so they list none.
fn error_statuses(operation: &Operation) -> Vec<u16> {
    let mut statuses = statuses_before_limits(operation);
    // Every route but the health checks counts its requests (spec section 15.4).
    if !matches!(operation.id, "getHealth" | "getReady") {
        statuses.push(429);
        statuses.sort_unstable();
    }
    statuses
}

fn statuses_before_limits(operation: &Operation) -> Vec<u16> {
    match operation.who {
        Who::Page => return Vec::new(),
        Who::ChatApp if matches!(operation.request, Body::Empty) => return vec![400, 401, 403, 404, 500],
        Who::ChatApp => return vec![400, 401, 403, 404, 413, 500],
        _ if matches!(operation.response, Body::WebSocket) => return vec![400, 401, 403, 404, 500],
        _ if matches!(operation.response, Body::Redirect) => return Vec::new(),
        // A host without the connector has no connector metadata.
        _ if operation.id == "getConnectorResource" => return vec![404],
        _ => {}
    }
    let writes = operation.method != "GET";
    let has_body = !matches!(operation.request, Body::Empty);
    let mut statuses = Vec::new();
    if has_body || !operation.query.is_empty() || operation.key == Key::Required {
        statuses.push(400);
    }
    if !matches!(operation.who, Who::Anyone | Who::CodeHolder) {
        statuses.push(401);
    }
    // Every signed-in route refuses a person whose account was deleted
    // (D414).
    if operation.path.contains("{id}") || !matches!(operation.who, Who::Anyone | Who::CodeHolder) {
        statuses.push(403);
    }
    if operation.path.contains('{') || operation.id == "acceptGrantOffer" {
        statuses.push(404);
    }
    if (writes && operation.who != Who::CodeHolder) || operation.id == "listChanges" {
        statuses.push(409);
    }
    if has_body {
        statuses.push(413);
    }
    if writes && operation.who != Who::CodeHolder && operation.id != "acceptGrantOffer" {
        statuses.push(422);
    }
    if operation.who != Who::Anyone {
        statuses.push(500);
    }
    statuses
}

/// Who may call an operation, in plain words, with each kind of caller explained.
fn who(who: Who) -> String {
    const FILTER: &str = "The access filter in the Athletic Standard library checks everything the host returns, so";
    match who {
        Who::Anyone => "Who may call: anyone. No access token is needed.".to_string(),
        Who::SignedIn => "Who may call: any signed-in person. The request carries an access token, a short-lived key that the host's sign-in provider gives an app.".to_string(),
        Who::Owner => {
            "Who may call: the record's owner, the athlete the record belongs to, through an app that is not disconnected from the record (D270).".to_string()
        }
        Who::OwnerOrCoach => "Who may call: the owner, or a coach with an active grant through this app. A grant is the athlete's permission for a coach to see or add chosen parts of the record.".to_string(),
        Who::Coach(permission) => format!(
            "Who may call: a coach with an active grant through this app, whose data categories cover what the version 3.0.0 permission `{}` covered (D262, D348). A data category is a group of data, such as `daily_sleep` or `location`. {FILTER} the coach gets only what the grant allows (D340).",
            permission.as_str()
        ),
        Who::Recipient => format!("Who may call: the owner through any app, a coach, or a service. A service is a program that adds data it fetches from providers, such as Garmin. {FILTER} each caller gets only what they are allowed (D340)."),
        Who::Controller => "Who may call: the owner through a main app, or the record's guardian while the guardian has control (D343, D346). A main app is an app that gets the whole record. A guardian is a parent or other adult who decides who may see a young athlete's record.".to_string(),
        Who::OwnerApp => "Who may call: the owner, through any app that is not disconnected from the record (D343). The app does not need to be a main app.".to_string(),
        Who::Service => "Who may call: a service with an active service grant (D344). A service is a program that adds data it fetches from providers, such as Garmin.".to_string(),
        Who::ChatApp => "Who may call: a person signed in to a chat app. The access token's audience is the `/mcp` address, not the host API's, and any app the sign-in provider registered may call. The athlete approves each app on the approval page before it reads or saves anything.".to_string(),
        Who::Page => "Who may call: a person in a browser, signed in on the host's pages. The session cookie names them, and every form carries the session's form token.".to_string(),
        Who::CodeHolder => {
            "Who may call: anyone who holds the single-use activation code. No access token is needed. The destination host, the host the record is moving to, makes this call.".to_string()
        }
    }
}

fn path_parameters(path: &str) -> Vec<&str> {
    path.split('/').filter_map(|segment| segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}'))).collect()
}

fn path_schema(name: &str, components: &mut Components) -> Value {
    match name {
        "id" => components.use_of(shapes::athlete_id()),
        "record_id" => components.use_of(record_id()),
        "client_id" => {
            json!({ "type": "string", "minLength": 1, "description": "The app's client ID, percent-encoded." })
        }
        _ => json!({ "type": "string", "minLength": 1 }),
    }
}

/// The docs site's copy of the description as JSON text, ending with a newline.
pub fn generate_bundled() -> String {
    let mut text = athleticstandard::json::to_pretty(&bundled());
    text.push('\n');
    text
}

/// The description with the record schemas it points at copied in, so it needs no
/// other file. The docs site builds its API pages from this copy, because it follows
/// only references inside one file (D365). The published description in
/// `schema/<version>/` keeps pointing at the published schemas.
///
/// The copy is also written for the site's readers. Each tag gets its label as the
/// name of its menu group, and the text leaves out decision numbers, which readers of
/// the site cannot follow.
pub fn bundled() -> Value {
    let mut document =
        bundle(&description(), &record_schemas()).expect("the description's references to the record schemas resolve");
    document["tags"] = tags(true);
    without_decision_numbers(&mut document);
    document
}

/// The keys whose text is prose for readers, as opposed to names, patterns, or values.
const PROSE: &[&str] = &["summary", "description", "title"];

/// Remove decision numbers, such as `(D270)`, from every prose text in `value`: the
/// fields in [`PROSE`] and the description's own `x-athleticstandard-` notes.
fn without_decision_numbers(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                let prose = PROSE.contains(&key.as_str()) || key.starts_with("x-athleticstandard-");
                match child {
                    Value::String(text) if prose => *text = athleticstandard::mdx::without_decision_numbers(text),
                    _ => without_decision_numbers(child),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(without_decision_numbers),
        _ => {}
    }
}

/// The record schemas the description points at, by file name. They are built from
/// the model in the same way as the published files beside the description.
pub fn record_schemas() -> Vec<(String, Value)> {
    let document = |schema: SchemaRef, file: &str, title: &str| {
        let id = format!("https://athleticstandard.ai/schema/{ATHLETIC_STANDARD_VERSION}/{file}");
        (file.to_string(), json_schema::document(schema, &id, title))
    };
    vec![
        document(package::package_schema(), shapes::PACKAGE_SCHEMA_FILE, "Athletic Standard portable package document"),
        document(
            package::measurement_series_file_schema(),
            shapes::SERIES_SCHEMA_FILE,
            "Athletic Standard measurement-series file",
        ),
    ]
}

/// Where a JSON Schema document's references to its own definitions start.
const DEFINITIONS: &str = "#/$defs/";

/// The component name of each copied definition: file, then definition name.
type Names = BTreeMap<String, BTreeMap<String, String>>;

/// One OpenAPI document with no reference to another file.
///
/// `documents` are the JSON Schema documents that `description` points into, by the
/// file name its references use. Each reference to another file is replaced by the
/// content it points at. The definitions (`$defs`) of each referenced document are
/// copied into `components/schemas` as `<file name up to its first dot>.<name>`, such
/// as `athleticstandard.__schema0`, and the copied content points at them there.
/// A definition that an earlier document also has is copied once, under the earlier
/// document's name, when its text and the text of every definition it reaches are
/// the same in both. Keys keep their order, and the copied definitions follow the
/// existing ones in the order of `documents`, so the result is the same on every run.
///
/// An error names a reference that cannot be placed: one into a file not given, one
/// that points at nothing, or a copied name that another definition already has.
pub fn bundle(description: &Value, documents: &[(String, Value)]) -> Result<Value, String> {
    let mut references = Vec::new();
    references_in(description, &mut references);
    let mut files = BTreeSet::new();
    for reference in &references {
        if let Some(file) = file_of(reference) {
            if !documents.iter().any(|(known, _)| known == file) {
                return Err(format!("{reference} points into a file that was not given"));
            }
            files.insert(file);
        }
    }

    let existing = description
        .pointer("/components/schemas")
        .and_then(Value::as_object)
        .ok_or("the description has no components/schemas")?;
    let mut names = Names::new();
    let mut copies: Vec<(String, &str, &Value)> = Vec::new();
    // A copied definition by its name and the text of everything it reaches.
    let mut kept: BTreeMap<(&str, BTreeMap<&str, String>), String> = BTreeMap::new();
    for (file, document) in documents.iter().filter(|(file, _)| files.contains(file.as_str())) {
        let Some(definitions) = document.get("$defs") else { continue };
        let definitions = definitions.as_object().ok_or_else(|| format!("$defs in {file} is not an object"))?;
        let stem = file.split('.').next().unwrap_or(file);
        for (name, body) in definitions {
            let key = (name.as_str(), reach(definitions, name, file)?);
            let component = match kept.get(&key) {
                Some(component) => component.clone(),
                None => {
                    let component = format!("{stem}.{name}");
                    let allowed = component.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
                    if !allowed {
                        return Err(format!("{component} is not a name OpenAPI allows for a schema"));
                    }
                    if existing.contains_key(&component) || kept.values().any(|known| *known == component) {
                        return Err(format!("{component} would replace another definition"));
                    }
                    copies.push((component.clone(), file.as_str(), body));
                    kept.insert(key, component.clone());
                    component
                }
            };
            names.entry(file.clone()).or_default().insert(name.clone(), component);
        }
    }

    let mut out = description.clone();
    replace_outside(&mut out, documents, &names)?;
    let schemas = out.pointer_mut("/components/schemas").and_then(Value::as_object_mut).expect("checked above");
    for (component, file, body) in copies {
        let mut body = body.clone();
        point_inside(&mut body, file, &names)?;
        schemas.insert(component, body);
    }
    let unresolved = unresolved_references(&out);
    if !unresolved.is_empty() {
        return Err(format!("these references do not resolve: {}", unresolved.join(", ")));
    }
    Ok(out)
}

/// The references in a document that do not start with `#/` or that point at nothing
/// in it, each once, sorted. A file the docs site can read has none.
pub fn unresolved_references(document: &Value) -> Vec<String> {
    let mut references = Vec::new();
    references_in(document, &mut references);
    let unresolved: BTreeSet<&str> = references
        .into_iter()
        .filter(|reference| !reference.starts_with("#/") || document.pointer(&reference[1..]).is_none())
        .collect();
    unresolved.into_iter().map(str::to_string).collect()
}

/// Every `$ref` text in `value`, in document order.
fn references_in<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                match (key.as_str(), child) {
                    ("$ref", Value::String(reference)) => out.push(reference),
                    _ => references_in(child, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| references_in(item, out)),
        _ => {}
    }
}

/// The file a reference points into, or `None` for a reference inside the document.
fn file_of(reference: &str) -> Option<&str> {
    (!reference.starts_with('#')).then(|| reference.split('#').next().unwrap_or(reference))
}

/// The definition a reference inside a JSON Schema document points at, if any.
fn definition_name(reference: &str) -> Option<&str> {
    reference.strip_prefix(DEFINITIONS).map(|rest| rest.split('/').next().unwrap_or(rest))
}

/// The text of a definition and of every definition it reaches, by name.
fn reach<'a>(
    definitions: &'a Map<String, Value>,
    start: &'a str,
    file: &str,
) -> Result<BTreeMap<&'a str, String>, String> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![start];
    while let Some(name) = waiting.pop() {
        if found.contains_key(name) {
            continue;
        }
        let body = definitions.get(name).ok_or_else(|| format!("{file} points at the missing definition {name}"))?;
        found.insert(name, body.to_string());
        let mut inner = Vec::new();
        references_in(body, &mut inner);
        waiting.extend(inner.into_iter().filter_map(definition_name));
    }
    Ok(found)
}

/// Replace each reference to another file with a copy of the content it points at.
fn replace_outside(value: &mut Value, documents: &[(String, Value)], names: &Names) -> Result<(), String> {
    if let Some(reference) = value.get("$ref").and_then(Value::as_str).filter(|reference| file_of(reference).is_some())
    {
        let reference = reference.to_string();
        if value.as_object().map_or(0, Map::len) > 1 {
            return Err(format!("{reference} has other keys beside it, which a bundle cannot keep"));
        }
        let (file, pointer) = reference.split_once('#').unwrap_or((reference.as_str(), ""));
        if pointer.is_empty() {
            return Err(format!("{reference} points at a whole file instead of a part of one"));
        }
        let document = documents.iter().find(|(known, _)| known == file).map(|(_, document)| document);
        let mut content = document
            .and_then(|document| document.pointer(pointer))
            .ok_or_else(|| format!("{reference} points at nothing"))?
            .clone();
        point_inside(&mut content, file, names)?;
        *value = content;
        return Ok(());
    }
    match value {
        Value::Object(map) => map.values_mut().try_for_each(|child| replace_outside(child, documents, names)),
        Value::Array(items) => items.iter_mut().try_for_each(|item| replace_outside(item, documents, names)),
        _ => Ok(()),
    }
}

/// Point the references in content copied from `file` at the copied definitions.
fn point_inside(value: &mut Value, file: &str, names: &Names) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                if let ("$ref", Value::String(reference)) = (key.as_str(), &mut *child) {
                    let name = definition_name(reference).ok_or_else(|| {
                        format!("{file} has the reference {reference}, which is not to one of its definitions")
                    })?;
                    let component = names
                        .get(file)
                        .and_then(|names| names.get(name))
                        .ok_or_else(|| format!("{file} points at the missing definition {name}"))?;
                    let tail = &reference[DEFINITIONS.len() + name.len()..];
                    *reference = format!("{PREFIX}{component}{tail}");
                } else {
                    point_inside(child, file, names)?;
                }
            }
            Ok(())
        }
        Value::Array(items) => items.iter_mut().try_for_each(|item| point_inside(item, file, names)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_has_a_unique_id_and_route() {
        let routes = routes();
        let mut ids = std::collections::BTreeSet::new();
        let mut routes_seen = std::collections::BTreeSet::new();
        for route in &routes {
            assert!(ids.insert(route.operation.id), "{} is listed twice", route.operation.id);
            assert!(
                routes_seen.insert((route.operation.method, route.operation.path)),
                "{} {} is listed twice",
                route.operation.method,
                route.operation.path
            );
        }
    }

    #[test]
    fn every_reference_points_at_a_definition() {
        let description = description();
        let schemas = description["components"]["schemas"].as_object().unwrap();
        let text = description.to_string();
        for (index, _) in text.match_indices(PREFIX) {
            let rest = &text[index + PREFIX.len()..];
            let name: String = rest.chars().take_while(|c| *c != '"').collect();
            assert!(schemas.contains_key(&name), "{name} is referenced but not defined");
        }
    }

    /// Two small schema files. `same` has the same text in both and reaches only
    /// itself. `differs` does not. `wraps` has the same text in both, but it reaches
    /// `differs`, so its meaning is not the same.
    fn two_files() -> Vec<(String, Value)> {
        let file = |kind: &str| {
            json!({
                "properties": {
                    "same": { "$ref": "#/$defs/same" },
                    "wraps": { "$ref": "#/$defs/wraps" }
                },
                "$defs": {
                    "same": { "type": "array", "items": { "$ref": "#/$defs/same" } },
                    "differs": { "type": kind },
                    "wraps": { "type": "array", "items": { "$ref": "#/$defs/differs" } }
                }
            })
        };
        vec![("a.schema.json".to_string(), file("string")), ("b.schema.json".to_string(), file("number"))]
    }

    fn openapi(references: &[&str]) -> Value {
        let options: Vec<Value> = references.iter().map(|reference| json!({ "$ref": reference })).collect();
        json!({ "openapi": "3.1.0", "components": { "schemas": { "Both": { "anyOf": options } } } })
    }

    #[test]
    fn a_bundle_copies_a_shared_definition_once_and_keeps_different_ones_apart() {
        let bundled = bundle(
            &openapi(&[
                "a.schema.json#/properties/same",
                "b.schema.json#/properties/same",
                "b.schema.json#/properties/wraps",
            ]),
            &two_files(),
        )
        .unwrap();
        let schemas = bundled["components"]["schemas"].as_object().unwrap();
        let names: Vec<&str> = schemas.keys().map(String::as_str).collect();
        assert_eq!(names, ["Both", "a.same", "a.differs", "a.wraps", "b.differs", "b.wraps"]);
        assert_eq!(
            bundled["components"]["schemas"]["Both"]["anyOf"],
            json!([
                { "$ref": "#/components/schemas/a.same" },
                { "$ref": "#/components/schemas/a.same" },
                { "$ref": "#/components/schemas/b.wraps" }
            ])
        );
        assert_eq!(schemas["b.wraps"]["items"], json!({ "$ref": "#/components/schemas/b.differs" }));
        assert_eq!(schemas["a.same"]["items"], json!({ "$ref": "#/components/schemas/a.same" }));
        assert!(unresolved_references(&bundled).is_empty());
    }

    #[test]
    fn a_bundle_refuses_what_it_cannot_place() {
        let files = two_files();
        assert!(bundle(&openapi(&["c.schema.json#/properties/same"]), &files).unwrap_err().contains("not given"));
        assert!(bundle(&openapi(&["a.schema.json#/properties/none"]), &files)
            .unwrap_err()
            .contains("points at nothing"));
        assert!(bundle(&openapi(&["a.schema.json"]), &files).unwrap_err().contains("whole file"));
        let mut taken = openapi(&["a.schema.json#/properties/same"]);
        taken["components"]["schemas"]["a.same"] = json!({});
        assert!(bundle(&taken, &files).unwrap_err().contains("would replace another definition"));
    }
}
