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
                .ask("May the apps also add, change, and delete records of these kinds? [y] yes  [n] no ")
                .unwrap_or_default();
            let changes = changes.eq_ignore_ascii_case("y") || changes.eq_ignore_ascii_case("yes");
            Access::parse("choose", &names, changes).map_err(refuse)
        }
        _ => Err(refuse("nothing was changed: choose 1, 2, or 3")),
    }
}

/// The most characters the name of an app set up by hand may have.
const NAME_LIMIT: usize = 40;

/// Settings for an app the athlete set up by hand, with `ath mcp serve --app
/// <name>` (spec section 11). Without settings it would have full access.
fn add_by_hand(context: &mut Context<'_>, args: &Args, settings: Settings, name: &str, json: bool) -> CommandResult {
    let fits = !name.is_empty()
        && name.chars().count() <= NAME_LIMIT
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !fits {
        return Err(refuse(format!(
            "{name} cannot name an app: use up to {NAME_LIMIT} lower-case letters, digits, hyphens, or underscores"
        )));
    }
    let access = match access_from_options(args)? {
        Some(access) => access,
        None if context.is_interactive() && !json => ask_access(context)?,
        None => {
            return Err(refuse(format!(
                "{name} is not set up; give --access to set up an app you added by hand, or run ath mcp install for the apps ath knows"
            )))
        }
    };
    let cwd = context.io.cwd.clone();
    let record = match super::install::existing(&cwd, args.value("file").unwrap_or_default()).map_err(refuse)? {
        super::install::Record::Use(path) | super::install::Record::Create(path) => path,
    };
    let _ = settings;
    let settings = settings::update(&context.io.env, |fresh| {
        fresh.apps.insert(name.to_string(), settings::AppSettings { record: record.clone(), access: access.clone() });
        fresh.removed.remove(name);
        Ok(fresh.clone())
    })
    .map_err(refuse)?;
    context.report(settings_value(&settings));
    if json {
        return context.say_json(&settings_value(&settings));
    }
    context.say(&format!(
        "Saved the settings for {name}: {}. It uses {}. Start it with ath mcp serve --app {name}; a running app uses it from its next request.",
        access.describe(),
        record.display()
    ))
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
            if super::apps::find(app).is_some() {
                return Err(refuse(format!("{app} is not set up; run ath mcp install {app} first")));
            }
            return add_by_hand(context, args, settings, app, json);
        }
    } else if args.value("file").is_some() {
        return Err(refuse("--file goes with the name of an app you set up by hand"));
    }
    if settings.apps.is_empty() {
        return Err(refuse("no AI app is set up; run ath mcp install first"));
    }
    let chosen = match access_from_options(args)? {
        Some(access) => Some(access),
        None if context.is_interactive() && !json => Some(ask_access(context)?),
        None => None,
    };
    // A new record for an app. The record of an app ath knows is its entry's
    // business too, so ath mcp install changes it.
    let record = match (&app, args.value("file")) {
        (Some(app), Some(file)) => {
            if super::apps::find(app).is_some() {
                return Err(refuse(format!(
                    "{app}'s record is changed with ath mcp install {app} --file <path>, which updates its entry too"
                )));
            }
            match super::install::existing(&context.io.cwd, file).map_err(refuse)? {
                super::install::Record::Use(path) | super::install::Record::Create(path) => Some(path),
            }
        }
        _ => None,
    };
    if chosen.is_some() || record.is_some() {
        // Changed on the file as it is now, so another command's change stays.
        settings = settings::update(&context.io.env, |fresh| {
            for (name, entry) in fresh.apps.iter_mut() {
                if app.as_ref().is_none_or(|app| app == name) {
                    if let Some(chosen) = &chosen {
                        entry.access = chosen.clone();
                    }
                    if let Some(record) = &record {
                        entry.record = record.clone();
                    }
                }
            }
            Ok(fresh.clone())
        })
        .map_err(refuse)?;
        context.report(settings_value(&settings));
        if !json {
            let who = app.clone().unwrap_or_else(|| "every app".to_string());
            let mut said = match &chosen {
                Some(chosen) => format!("{who} now has {}.", chosen.describe()),
                None => format!("{who} keeps its access."),
            };
            if let Some(record) = &record {
                said.push_str(&format!(" It uses {}.", record.display()));
            }
            said.push_str(" A running app uses it from its next request.");
            context.say(&said)?;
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
