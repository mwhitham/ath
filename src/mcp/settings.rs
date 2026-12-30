//! The connector's settings: for each AI app, the record it uses and what it may
//! see (spec sections 11 and 13), and this computer's link to a hosted
//! connector (section 15.2).
//!
//! They live in `mcp.json` in the Athletic Standard settings folder, outside the
//! record, so a copy of a record never carries another computer's permissions.
//! The folder is readable only by its owner, and the file is replaced in one step.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::access::{
    category_info, AccessDescription, AccessOperation, Category, CategoryPermission, DetailLevel, RecipientKind,
    SharingLevel,
};

/// The settings file's name.
pub const FILE_NAME: &str = "mcp.json";

/// What one AI app may do with its record (spec section 13.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "level", rename_all = "kebab-case")]
pub enum Access {
    /// Every tool, with the whole record.
    Full,
    /// Every tool that only reads, with the whole record.
    ReadOnly,
    /// The tools for chosen data categories, with each read filtered.
    Choose {
        /// The categories the app may read, by name.
        categories: Vec<String>,
        /// The app may also add, change, and delete records in them.
        #[serde(default)]
        changes: bool,
    },
}

impl Access {
    /// The level's name, as `--access` takes it.
    pub fn name(&self) -> &'static str {
        match self {
            Access::Full => "full",
            Access::ReadOnly => "read-only",
            Access::Choose { .. } => "choose",
        }
    }

    /// A plain-English line for `ath mcp status`.
    pub fn describe(&self) -> String {
        match self {
            Access::Full => "full access".to_string(),
            Access::ReadOnly => "read only".to_string(),
            Access::Choose { categories, changes } => format!(
                "{}: {}",
                if *changes { "chosen data, with changes" } else { "chosen data, read only" },
                categories.join(", ")
            ),
        }
    }

    /// Build the access from `--access` and `--share`.
    pub fn parse(level: &str, categories: &[String], changes: bool) -> Result<Access, String> {
        match level {
            "full" | "read-only" if !categories.is_empty() || changes => {
                Err(format!("--share and --changes go with --access choose, not --access {level}"))
            }
            "full" => Ok(Access::Full),
            "read-only" => Ok(Access::ReadOnly),
            "choose" => {
                if categories.is_empty() {
                    return Err("--access choose needs at least one --share category".to_string());
                }
                let mut names = Vec::new();
                for name in categories {
                    let category = Category::parse(name)
                        .ok_or_else(|| {
                            format!(
                                "{name} is not a data category; the names are listed at https://ath.fit/docs/reference/format/data-categories/index"
                            )
                        })?;
                    if granted_level(category).is_none() {
                        return Err(format!(
                            "{name} is never shared with an app; a person can share it only with one named coach"
                        ));
                    }
                    if !names.contains(&category.as_str().to_string()) {
                        names.push(category.as_str().to_string());
                    }
                }
                Ok(Access::Choose { categories: names, changes })
            }
            other => Err(format!("--access is full, read-only, or choose, not {other}")),
        }
    }

    /// What both accesses allow: each narrows what the other gives.
    pub fn narrow(&self, other: &Access) -> Access {
        match (self, other) {
            (Access::Full, other) | (other, Access::Full) => other.clone(),
            (Access::ReadOnly, Access::ReadOnly) => Access::ReadOnly,
            (Access::ReadOnly, Access::Choose { categories, .. })
            | (Access::Choose { categories, .. }, Access::ReadOnly) => {
                Access::Choose { categories: categories.clone(), changes: false }
            }
            (Access::Choose { categories: mine, changes: a }, Access::Choose { categories: theirs, changes: b }) => {
                Access::Choose {
                    categories: mine.iter().filter(|name| theirs.contains(name)).cloned().collect(),
                    changes: *a && *b,
                }
            }
        }
    }

    /// The access description the core filter reads, for chosen data. `None`
    /// for full access and read only, which see the whole record.
    pub fn description(&self) -> Option<AccessDescription> {
        let Access::Choose { categories, changes } = self else { return None };
        let mut operations = vec![AccessOperation::Read];
        if *changes {
            operations.extend([AccessOperation::Add, AccessOperation::Change, AccessOperation::Delete]);
        }
        let permissions = categories
            .iter()
            .filter_map(|name| Category::parse(name))
            .filter_map(|category| {
                Some(CategoryPermission {
                    category,
                    detail: granted_level(category)?,
                    operations: operations.clone(),
                    window_start: None,
                    window_end: None,
                    ends_at: None,
                })
            })
            .collect();
        Some(AccessDescription {
            recipient_kind: RecipientKind::App,
            permissions,
            ends_at: None,
            full: None,
            author_id: None,
        })
    }
}

/// The most detail an app may be given in `category`: the highest level whose
/// default is not private or never shared. `None` when an app may not have the
/// category at all.
pub fn granted_level(category: Category) -> Option<DetailLevel> {
    let info = category_info(category);
    [DetailLevel::Detail, DetailLevel::Summary, DetailLevel::Status].into_iter().find(|level| {
        matches!(
            info.level_for(*level),
            Some(SharingLevel::Allowed | SharingLevel::Optional | SharingLevel::Restricted)
        )
    })
}

/// The categories an app may be given, in published order.
pub fn shareable() -> Vec<Category> {
    Category::ALL.iter().copied().filter(|category| granted_level(*category).is_some()).collect()
}

/// One AI app's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    /// The record the app uses, as an absolute path.
    pub record: PathBuf,
    pub access: Access,
}

/// This computer's link to a hosted connector (spec section 15.2). The sign-in
/// itself is in the password store, never here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkSettings {
    /// The host's public address, such as `https://host.example`.
    pub host: String,
    /// The WebSocket address the host named in `/v1/capabilities`.
    pub links: String,
    /// The record the host's chat calls run on, as an absolute path. Each call
    /// runs with the chat app's approval on the host, as the host sends it.
    pub record: PathBuf,
    /// The sign-in provider the host named.
    pub issuer: String,
    /// The host's public client for computers, at that provider.
    pub client_id: String,
    /// The audience the computer's tokens are asked for.
    pub resource: String,
    /// The `ath` program the login item starts.
    pub program: PathBuf,
    /// When the link was made, in UTC.
    pub linked_at: String,
    /// This computer's own link identity, made fresh by `ath mcp link` and sent
    /// in the link's hello, so a goodbye from this computer ends only its own
    /// link. Empty in settings written before 3.3.0's link identity.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub computer_id: String,
}

/// Every app's settings, and this computer's link to a hosted connector.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub apps: BTreeMap<String, AppSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkSettings>,
    /// Apps whose settings `ath mcp remove` took out, both the apps ath knows
    /// and those set up by hand. A chat may still run `ath mcp serve --app
    /// <name>`, or an entry ath cannot see may still start it, and with no
    /// settings it would have full access. So the connector refuses them until
    /// `ath mcp install` or `ath mcp access` sets them up again
    /// (D399).
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub removed: std::collections::BTreeSet<String>,
}

/// The Athletic Standard settings folder, from the environment: `~/Library/
/// Application Support/athleticstandard` on macOS, `$XDG_CONFIG_HOME/
/// athleticstandard` or `~/.config/athleticstandard` on Linux, and
/// `%APPDATA%\athleticstandard` on Windows.
pub fn folder(env: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    let var = |name: &str| env.get(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let missing = || "the settings folder needs HOME (or APPDATA on Windows) to be set".to_string();
    if cfg!(windows) {
        return Ok(var("APPDATA").ok_or_else(missing)?.join("athleticstandard"));
    }
    if cfg!(target_os = "macos") {
        return Ok(var("HOME").ok_or_else(missing)?.join("Library/Application Support/athleticstandard"));
    }
    match var("XDG_CONFIG_HOME") {
        Some(config) => Ok(config.join("athleticstandard")),
        None => Ok(var("HOME").ok_or_else(missing)?.join(".config/athleticstandard")),
    }
}

/// Read the settings. A missing file is empty settings.
pub fn load(env: &BTreeMap<String, String>) -> Result<Settings, String> {
    let path = folder(env)?.join(FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| format!("{} is not valid: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// Write the settings in one step, readable only by their owner.
/// Change the settings as they are on disk now: hold the settings lock, read
/// the file again, apply `change`, and save. Two `ath` commands that each wait
/// on a question or a sign-in can then never undo each other's change.
pub fn update<T>(
    env: &BTreeMap<String, String>,
    change: impl FnOnce(&mut Settings) -> Result<T, String>,
) -> Result<T, String> {
    let folder = folder(env)?;
    std::fs::create_dir_all(&folder).map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    private(&folder, true);
    let path = folder.join(format!("{FILE_NAME}.lock"));
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    lock.lock().map_err(|error| format!("cannot lock {}: {error}", path.display()))?;
    let mut settings = load(env)?;
    let value = change(&mut settings)?;
    save(env, &settings)?;
    let _ = lock.unlock();
    Ok(value)
}

pub fn save(env: &BTreeMap<String, String>, settings: &Settings) -> Result<PathBuf, String> {
    let text = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())? + "\n";
    write_private(env, FILE_NAME, &text)
}

/// Write a file in the settings folder in one step, readable only by its owner.
pub fn write_private(env: &BTreeMap<String, String>, name: &str, text: &str) -> Result<PathBuf, String> {
    let folder = folder(env)?;
    std::fs::create_dir_all(&folder).map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    private(&folder, true);
    let path = folder.join(name);
    let temporary = folder.join(format!(".{name}.{}", uuid::Uuid::new_v4().simple()));
    // The new file is private from its first byte.
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&temporary).and_then(|mut file| {
        use std::io::Write;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("cannot write {}: {error}", temporary.display()));
    }
    std::fs::rename(&temporary, &path).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        format!("cannot replace {}: {error}", path.display())
    })?;
    Ok(path)
}

#[cfg(unix)]
fn private(path: &Path, folder: bool) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(if folder { 0o700 } else { 0o600 }));
}

#[cfg(not(unix))]
fn private(_: &Path, _: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_parse_and_chosen_data_holds_only_what_an_app_may_have() {
        assert_eq!(Access::parse("full", &[], false), Ok(Access::Full));
        assert!(Access::parse("full", &["daily_sleep".into()], false).is_err());
        assert!(Access::parse("choose", &[], false).is_err());
        assert!(Access::parse("everything", &[], false).is_err());
        let chosen =
            Access::parse("choose", &["completed_workouts".into(), "completed_workouts".into()], true).unwrap();
        assert_eq!(chosen, Access::Choose { categories: vec!["completed_workouts".into()], changes: true });
        let description = chosen.description().unwrap();
        assert_eq!(description.permissions.len(), 1);
        assert!(description.permissions[0].operations.contains(&AccessOperation::Change));
        // A private category is never offered to an app.
        for category in Category::ALL {
            if crate::access::is_private(*category) {
                assert!(Access::parse("choose", &[category.as_str().to_string()], false).is_err(), "{category}");
            }
        }
        assert!(!shareable().is_empty());
    }

    #[test]
    fn two_accesses_narrow_to_what_both_allow() {
        let sleep =
            Access::Choose { categories: vec!["daily_sleep".into(), "completed_workouts".into()], changes: true };
        let workouts = Access::Choose { categories: vec!["completed_workouts".into()], changes: false };
        assert_eq!(Access::Full.narrow(&sleep), sleep);
        assert_eq!(sleep.narrow(&Access::Full), sleep);
        assert_eq!(Access::ReadOnly.narrow(&Access::Full), Access::ReadOnly);
        assert_eq!(
            Access::ReadOnly.narrow(&sleep),
            Access::Choose { categories: vec!["daily_sleep".into(), "completed_workouts".into()], changes: false }
        );
        assert_eq!(
            sleep.narrow(&workouts),
            Access::Choose { categories: vec!["completed_workouts".into()], changes: false }
        );
    }

    #[test]
    fn settings_round_trip_through_a_private_file() {
        let home = tempfile::tempdir().unwrap();
        let mut env = BTreeMap::new();
        env.insert("HOME".to_string(), home.path().display().to_string());
        env.insert("APPDATA".to_string(), home.path().display().to_string());
        env.insert("XDG_CONFIG_HOME".to_string(), String::new());
        assert_eq!(load(&env).unwrap(), Settings::default());
        let mut settings = Settings::default();
        settings.apps.insert(
            "codex".into(),
            AppSettings { record: PathBuf::from("/athlete/athlete.ath.sqlite"), access: Access::ReadOnly },
        );
        let path = save(&env, &settings).unwrap();
        assert_eq!(load(&env).unwrap(), settings);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = path;
    }

    #[test]
    fn an_update_keeps_a_change_made_since_the_settings_were_read() {
        let home = tempfile_home();
        let mut env = BTreeMap::new();
        env.insert("HOME".to_string(), home.display().to_string());
        env.insert("APPDATA".to_string(), home.display().to_string());
        let mut first = Settings::default();
        first.apps.insert("one".into(), AppSettings { record: PathBuf::from("/a.ath.sqlite"), access: Access::Full });
        save(&env, &first).unwrap();
        let stale = load(&env).unwrap();
        // Another command adds an app after this one read the file.
        update(&env, |fresh| {
            fresh
                .apps
                .insert("two".into(), AppSettings { record: PathBuf::from("/b.ath.sqlite"), access: Access::ReadOnly });
            Ok(())
        })
        .unwrap();
        update(&env, |fresh| {
            fresh.apps.get_mut("one").unwrap().access = Access::ReadOnly;
            Ok(())
        })
        .unwrap();
        let now = load(&env).unwrap();
        assert!(now.apps.contains_key("two"), "the other command's app stays");
        assert_eq!(now.apps["one"].access, Access::ReadOnly);
        assert!(!stale.apps.contains_key("two"));
        let _ = std::fs::remove_dir_all(&home);
    }

    fn tempfile_home() -> PathBuf {
        let home = std::env::temp_dir().join(format!("ath-settings-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&home).unwrap();
        home
    }
}
