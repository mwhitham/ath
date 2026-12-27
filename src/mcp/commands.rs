//! The `ath mcp` commands a person runs (spec section 11): `access` now, and the
//! install, status, and remove commands with the menu they share.

use crate::access::category_info;
use crate::cli::parse::Args;
use crate::cli::runtime::{refuse, CommandResult, Context, Failure};
use crate::json::Value;

use super::settings::{self, Access, Settings};

/// Ask what the apps may see, at a terminal (spec section 13.1).
pub fn ask_access(context: &mut Context<'_>) -> Result<Access, Failure> {
    context.say("What may these AI apps see and do?")?;
    context.say("  1. Full access: every ath command, with your whole record")?;
    context.say("  2. Read only: every command that only reads, and no changes")?;
    context.say("  3. Choose what to share: only the kinds of data you pick")?;
    let choice = context.ask("Choose 1, 2, or 3: ").unwrap_or_default();
    match choice.as_str() {
        "1" => Ok(Access::Full),
        "2" => Ok(Access::ReadOnly),
        "3" => {
            let offered = settings::shareable();
            for (index, category) in offered.iter().enumerate() {
                context.say(&format!(
                    "  {:>2}. {}: {}",
                    index + 1,
                    category.as_str(),
                    category_info(*category).covers
                ))?;
            }
            let typed = context.ask("Type the numbers to share, separated by spaces: ").unwrap_or_default();
            let mut names = Vec::new();
            for word in typed.split_whitespace() {
                let index: usize = word.parse().map_err(|_| refuse(format!("{word} is not one of the numbers")))?;
                let category = offered
                    .get(index.wrapping_sub(1))
                    .ok_or_else(|| refuse(format!("{word} is not one of the numbers")))?;
                names.push(category.as_str().to_string());
            }
            let changes = context
                .ask("May the apps also add and change records of these kinds? [y] yes  [n] no ")
                .unwrap_or_default();
            let changes = changes.eq_ignore_ascii_case("y") || changes.eq_ignore_ascii_case("yes");
            Access::parse("choose", &names, changes).map_err(refuse)
        }
        _ => Err(refuse("nothing was changed: choose 1, 2, or 3")),
    }
}

/// The access the options give, or `None` when no `--access` was given.
pub fn access_from_options(args: &Args) -> Result<Option<Access>, Failure> {
    let shared = args.values("share");
    let changes = args.flag("changes");
    match args.value("access") {
        Some(level) => Access::parse(level, &shared, changes).map(Some).map_err(refuse),
        None if !shared.is_empty() || changes => Err(refuse("--share and --changes go with --access choose")),
        None => Ok(None),
    }
}

fn settings_value(settings: &Settings) -> Value {
    let apps: Vec<Value> = settings
        .apps
        .iter()
        .map(|(name, app)| {
            serde_json::json!({
                "app": name,
                "record": app.record.display().to_string(),
                "access": serde_json::to_value(&app.access).unwrap_or(Value::Null),
            })
        })
        .collect();
    serde_json::json!({ "apps": apps })
}

/// `ath mcp access [app]`: show or change what one app, or every app, may see.
pub fn access(context: &mut Context<'_>, args: &Args) -> CommandResult {
    let json = args.flag("json");
    let mut settings = settings::load(&context.io.env).map_err(refuse)?;
    let app = args.argument("app").map(str::to_string);
    if let Some(app) = &app {
        if !settings.apps.contains_key(app) {
            return Err(refuse(format!("{app} is not set up; run ath mcp install {app} first")));
        }
    }
    if settings.apps.is_empty() {
        return Err(refuse("no AI app is set up; run ath mcp install first"));
    }
    let chosen = match access_from_options(args)? {
        Some(access) => Some(access),
        None if context.is_interactive() && !json => Some(ask_access(context)?),
        None => None,
    };
    if let Some(chosen) = chosen {
        for (name, entry) in settings.apps.iter_mut() {
            if app.as_ref().is_none_or(|app| app == name) {
                entry.access = chosen.clone();
            }
        }
        settings::save(&context.io.env, &settings).map_err(refuse)?;
        context.report(settings_value(&settings));
        if !json {
            let who = app.clone().unwrap_or_else(|| "every app".to_string());
            context.say(&format!("{who} now has {}. A new chat picks it up.", chosen.describe()))?;
        }
    }
    if json {
        return context.say_json(&settings_value(&settings));
    }
    if context.outcome.is_none() {
        for (name, entry) in &settings.apps {
            context.say(&format!("{name}: {} ({})", entry.access.describe(), entry.record.display()))?;
        }
    }
    Ok(())
}
