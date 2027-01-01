//! The two views an AI app that shows MCP Apps draws beside a tool's answer
//! (spec section 12.9): a workout list for `records_list`, and a readings chart
//! for `series` and `recordings`.
//!
//! A view is an HTML page that the connector offers as an MCP resource at a
//! `ui://` address. A tool names its view in its `_meta`. The app reads the
//! page with `resources/read`, shows it in a sandboxed frame, and hands it the
//! tool's result in a message. The page draws only that result, so an app with
//! chosen data sees no more in a view than in the result. All of a page's code
//! is inline. It names no address, loads no file, and calls no tool: its only
//! messages to the app are its own start, its height, and the replies the
//! protocol needs. Every tool still returns its whole result as text and JSON,
//! because most apps show no views.
//!
//! `ath mcp serve` and the hosted connector in `ath-host` serve the same pages
//! with [`list`] and [`read`].

use rmcp::model::{ListResourcesResult, MetaObject, ReadResourceResult, Resource, ResourceContents};
use rmcp::ErrorData;

use crate::json::Value;

/// The media type of an MCP Apps view.
pub const MEDIA_TYPE: &str = "text/html;profile=mcp-app";

/// The MCP Apps protocol version the pages speak to the app, as a literal the
/// pages are built from.
macro_rules! protocol {
    () => {
        "2026-01-26"
    };
}

/// The MCP Apps protocol version the pages speak to the app.
pub const PROTOCOL: &str = protocol!();

/// One view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The workouts in a `records_list` result.
    Workouts,
    /// The readings in a `series` or `recordings` result, as a chart.
    Readings,
}

/// A page: the style, the shared helpers, the view's own drawing, and the
/// messages with the app, all inline.
macro_rules! page {
    ($title:literal, $name:literal, $script:literal) => {
        concat!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n",
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n",
            "<title>",
            $title,
            "</title>\n<style>\n",
            include_str!("views/style.css"),
            "</style>\n</head>\n<body>\n<main id=\"view\"><p class=\"note\">Waiting for the answer.</p></main>\n",
            "<script>\n\"use strict\";\nvar VIEW = \"",
            $name,
            "\";\nvar VERSION = \"",
            env!("CARGO_PKG_VERSION"),
            "\";\nvar PROTOCOL = \"",
            protocol!(),
            "\";\n",
            include_str!("views/common.js"),
            include_str!($script),
            include_str!("views/bridge.js"),
            "</script>\n</body>\n</html>\n"
        )
    };
}

const WORKOUTS: &str = page!("Workouts", "ath-workouts", "views/workouts.js");
const READINGS: &str = page!("Readings", "ath-readings", "views/readings.js");

impl View {
    /// Every view, in a fixed order.
    pub const ALL: [View; 2] = [View::Workouts, View::Readings];

    /// The view's address.
    pub fn uri(self) -> &'static str {
        match self {
            View::Workouts => "ui://ath/workouts.html",
            View::Readings => "ui://ath/readings.html",
        }
    }

    /// The resource's name.
    pub fn name(self) -> &'static str {
        match self {
            View::Workouts => "workouts",
            View::Readings => "readings",
        }
    }

    /// A short title for people.
    pub fn title(self) -> &'static str {
        match self {
            View::Workouts => "Workout list",
            View::Readings => "Readings chart",
        }
    }

    /// What the view draws, for the app and for the tools reference.
    pub fn description(self) -> &'static str {
        match self {
            View::Workouts => {
                "It shows each workout in the result with its time, length, results, and the totals its source reported."
            }
            View::Readings => {
                "It draws one chart for each source or recording in the result. Each chart also gives its lowest and highest values in words."
            }
        }
    }

    /// The whole page.
    pub fn html(self) -> &'static str {
        match self {
            View::Workouts => WORKOUTS,
            View::Readings => READINGS,
        }
    }

    /// The view at this address.
    pub fn find(uri: &str) -> Option<View> {
        View::ALL.into_iter().find(|view| view.uri() == uri)
    }
}

/// The MCP Apps extension's name in the capabilities. A client draws views
/// only when both it and the server name it there.
pub const EXTENSION: &str = "io.modelcontextprotocol/ui";

/// Point a tool to its view, in the `_meta` an app that shows views reads:
/// `ui.resourceUri`, and the older `ui/resourceUri` that the MCP Apps library
/// still writes beside it for apps that read only that one. ChatGPT reads
/// `ui.resourceUri` too, so its own older key is not needed.
pub fn point(meta: &mut MetaObject, view: View) {
    meta.insert("ui".into(), serde_json::json!({ "resourceUri": view.uri() }));
    meta.insert("ui/resourceUri".into(), Value::from(view.uri()));
}

/// The server's part of the capabilities for views: the extension, with no
/// settings.
pub fn extensions() -> rmcp::model::ExtensionCapabilities {
    let mut extensions = rmcp::model::ExtensionCapabilities::new();
    extensions.insert(EXTENSION.to_string(), crate::json::Map::new());
    extensions
}

/// What the app needs to know to show a page. The page reaches nothing
/// outside, so it lists no outside origins, and the app keeps its strictest
/// content security policy.
fn resource_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert("ui".into(), serde_json::json!({ "prefersBorder": true }));
    meta
}

/// The views, as the app lists resources.
pub fn list() -> ListResourcesResult {
    let resources = View::ALL
        .into_iter()
        .map(|view| {
            Resource::new(view.uri(), view.name())
                .with_title(view.title())
                .with_description(view.description())
                .with_mime_type(MEDIA_TYPE)
                .with_size(view.html().len() as u64)
                .with_meta(resource_meta())
        })
        .collect();
    ListResourcesResult::with_all_items(resources)
}

/// The page at this address. Any other address is not a resource here.
pub fn read(uri: &str) -> Result<ReadResourceResult, ErrorData> {
    let view = View::find(uri).ok_or_else(|| {
        ErrorData::resource_not_found(format!("there is no resource at {uri}"), Some(Value::from(uri)))
    })?;
    let contents =
        ResourceContents::text(view.html(), view.uri()).with_mime_type(MEDIA_TYPE).with_meta(resource_meta());
    Ok(ReadResourceResult::new(vec![contents]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_view_has_its_own_address_and_a_whole_page() {
        for view in View::ALL {
            assert_eq!(View::find(view.uri()), Some(view));
            assert!(view.uri().starts_with("ui://"), "{}", view.uri());
            let html = view.html();
            assert!(html.starts_with("<!doctype html>"), "{}", view.name());
            assert!(html.contains(&format!("var PROTOCOL = \"{PROTOCOL}\"")), "{}", view.name());
        }
        assert_eq!(View::find("ui://ath/other.html"), None);
    }

    /// A page names no address and loads nothing: no outside file, frame,
    /// style, or font, and no way for a script to reach a server.
    #[test]
    fn no_page_reaches_outside() {
        let reaching = [
            "http",
            "//",
            "src=",
            "href",
            "url(",
            "@import",
            "import(",
            "fetch",
            "xmlhttprequest",
            "websocket",
            "eventsource",
            "sendbeacon",
            "worker(",
            "open(",
            ".location",
            "<link",
            "<img",
            "<iframe",
            "<object",
            "<embed",
            "<form",
            "<base",
        ];
        for view in View::ALL {
            let page = view.html().to_lowercase();
            for word in reaching {
                assert!(!page.contains(word), "the {} page holds {word:?}", view.name());
            }
            // One inline style and one inline script, and nothing else to load.
            assert_eq!(page.matches("<script").count(), 1, "{}", view.name());
            assert_eq!(page.matches("<style").count(), 1, "{}", view.name());
            // The page asks the app for nothing more than the result it was
            // given: no tool call, no resource, no message to the chat.
            for asks in ["tools/", "resources/", "ui/message", "ui/open-link", "ui/update-model-context"] {
                assert!(!page.contains(asks), "the {} page asks for {asks}", view.name());
            }
        }
    }

    /// The tool names its view both ways, and the resource lists no outside
    /// origin, so the app keeps its strictest content security policy.
    #[test]
    fn a_tool_points_to_its_view_and_the_page_asks_for_no_origins() {
        let mut meta = MetaObject::new();
        point(&mut meta, View::Readings);
        assert_eq!(meta.0["ui"]["resourceUri"], "ui://ath/readings.html");
        assert_eq!(meta.0["ui/resourceUri"], "ui://ath/readings.html");
        let read = read(View::Workouts.uri()).unwrap();
        let contents = crate::json::to_value(&read.contents[0]);
        assert_eq!(contents["mimeType"], MEDIA_TYPE);
        assert_eq!(contents["text"], View::Workouts.html());
        assert!(contents["_meta"]["ui"].get("csp").is_none(), "{contents}");
        assert!(contents["_meta"]["ui"].get("domain").is_none(), "{contents}");
        assert_eq!(list().resources.len(), View::ALL.len());
    }
}
