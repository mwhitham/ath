//! What a permission says, and the rules every permission follows (D339,
//! D343–D345).

use crate::model::{calendar_date, utc_timestamp};
use crate::{model_enum, model_object};

use super::category::{category_info, Category, DetailLevel, SharingLevel};

model_enum! {
    /// What a recipient may do with a category.
    pub enum AccessOperation {
        /// Read records in the category.
        /// Stored as `read`.
        Read = "read",
        /// Add records in the category.
        /// Stored as `add`.
        Add = "add",
        /// Change records in the category that the recipient may change.
        /// Stored as `change`.
        Change = "change",
        /// Delete records in the category that the recipient may delete.
        /// Stored as `delete`.
        Delete = "delete",
    }
}

model_enum! {
    /// Who a permission is for. There are no teams (D339).
    pub enum RecipientKind {
        /// One named person, such as a coach.
        /// Stored as `person`.
        Person = "person",
        /// An app the athlete uses (D343).
        /// Stored as `app`.
        App = "app",
        /// A service that signs in as itself, such as a sync service (D344).
        /// Stored as `service`.
        Service = "service",
    }
}

model_object! {
    /// One category in a permission: how much of it, what the recipient may
    /// do, and when (D339, D345).
    pub struct CategoryPermission {
        /// The category.
        category: Category,
        /// How much of the category: `status`, `summary`, or `detail`. Each
        /// level includes the ones before it.
        detail: DetailLevel,
        /// What the recipient may do. At least one.
        operations: Vec<AccessOperation>,
        /// The first day of the data window, a calendar day `YYYY-MM-DD`.
        /// Absent means all history.
        window_start?: String = calendar_date(),
        /// The last day of the data window. Absent means everything new.
        window_end?: String = calendar_date(),
        /// When this category stops being shared, a UTC instant. A private
        /// category always has one.
        ends_at?: String = utc_timestamp(),
    }
}

model_object! {
    /// Everything one recipient may see and do with one record (D339).
    pub struct AccessDescription {
        /// Who the permission is for.
        recipient_kind: RecipientKind,
        /// The categories, each with its level, operations, and window.
        permissions: Vec<CategoryPermission>,
        /// When the whole permission ends, a UTC instant. Absent means no end.
        ends_at?: String = utc_timestamp(),
        /// True for the owner and for an app the owner marked as a main app:
        /// the whole record, with nothing filtered (D343).
        full?: bool,
        /// The author ID of the recipient, such as a coach's `coach_id`. The
        /// recipient always sees the records they wrote (D347).
        author_id?: String,
    }
}

impl AccessDescription {
    /// The owner's view: the whole record.
    pub fn full() -> AccessDescription {
        AccessDescription {
            recipient_kind: RecipientKind::App,
            permissions: Vec::new(),
            ends_at: None,
            full: Some(true),
            author_id: None,
        }
    }

    /// Whether this is the owner's view.
    pub fn is_full(&self) -> bool {
        self.full == Some(true)
    }

    /// Whether the permission has ended at `now`, a UTC instant.
    pub fn has_ended(&self, now: &str) -> bool {
        self.ends_at.as_deref().is_some_and(|end| end <= now)
    }

    /// The permission for `category` that allows `operation`, if any, at
    /// `now`.
    pub fn permission(&self, category: Category, operation: AccessOperation, now: &str) -> Option<&CategoryPermission> {
        if self.has_ended(now) {
            return None;
        }
        self.permissions.iter().find(|permission| {
            permission.category == category
                && permission.operations.contains(&operation)
                && !permission.ends_at.as_deref().is_some_and(|end| end <= now)
        })
    }

    /// Whether the recipient may `operation` in `category` at `now`.
    pub fn allows(&self, category: Category, operation: AccessOperation, now: &str) -> bool {
        self.is_full() || self.permission(category, operation, now).is_some()
    }

    /// Whether the recipient may `operation` in `category` at `level` or a
    /// lower one at `now`. A permission's level covers every operation it
    /// lists, so a route, which is `location` at the detail level, needs more
    /// than `location` at the summary level.
    pub fn allows_at(&self, category: Category, level: DetailLevel, operation: AccessOperation, now: &str) -> bool {
        self.is_full()
            || (!self.has_ended(now)
                && self.permissions.iter().any(|permission| {
                    permission.category == category
                        && permission.operations.contains(&operation)
                        && permission.detail >= level
                        && !permission.ends_at.as_deref().is_some_and(|end| end <= now)
                }))
    }

    /// Whether the recipient may read `category` at `level` for a record about
    /// `day` (`YYYY-MM-DD`, or `None` for a record with no day of its own).
    pub fn reads(&self, category: Category, level: DetailLevel, day: Option<&str>, now: &str) -> bool {
        if self.is_full() {
            return true;
        }
        if category == Category::AccountIdentity || self.has_ended(now) {
            return false;
        }
        self.permissions.iter().any(|permission| {
            permission.category == category
                && permission.operations.contains(&AccessOperation::Read)
                && permission.detail >= level
                && !permission.ends_at.as_deref().is_some_and(|end| end <= now)
                && day.is_none_or(|day| {
                    permission.window_start.as_deref().is_none_or(|start| day >= start)
                        && permission.window_end.as_deref().is_none_or(|end| day <= end)
                })
        })
    }

    /// Check the permission against the rules every permission follows. The
    /// first problem is returned as a sentence.
    pub fn check(&self) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        for permission in &self.permissions {
            check_permission(self.recipient_kind, permission)?;
            if !seen.insert(permission.category) {
                return Err(format!("{} is listed twice", permission.category));
            }
        }
        Ok(())
    }

    /// The private categories in this permission.
    pub fn private_categories(&self) -> Vec<Category> {
        self.permissions
            .iter()
            .filter(|permission| is_private(permission.category))
            .map(|permission| permission.category)
            .collect()
    }

    /// The restricted categories in this permission: each needs the athlete's
    /// confirmation (D345).
    pub fn restricted_categories(&self) -> Vec<Category> {
        self.permissions
            .iter()
            .filter(|permission| {
                category_info(permission.category).level_for(permission.detail) == Some(SharingLevel::Restricted)
            })
            .map(|permission| permission.category)
            .collect()
    }
}

/// Whether a category is private: never offered to apps or services, and
/// shared with one person only with an end date (D345).
pub fn is_private(category: Category) -> bool {
    let info = category_info(category);
    [info.summary, info.detail].into_iter().flatten().any(|level| level == SharingLevel::Private)
}

/// Check one category permission for a recipient kind.
pub fn check_permission(kind: RecipientKind, permission: &CategoryPermission) -> Result<(), String> {
    let category = permission.category;
    let info = category_info(category);
    if permission.operations.is_empty() {
        return Err(format!("{category} needs at least one operation"));
    }
    if category == Category::AccountIdentity {
        return Err("account_identity is never shared".into());
    }
    if category == Category::DataFreshness && permission.detail != DetailLevel::Status {
        return Err("data_freshness is shared only at the status level".into());
    }
    if info.level_for(permission.detail).is_none() {
        return Err(format!("{category} has no {} level", permission.detail));
    }
    if is_private(category) {
        if kind != RecipientKind::Person {
            return Err(format!("{category} is private and is never offered to an app or a service"));
        }
        if permission.ends_at.is_none() {
            return Err(format!("{category} is private, so sharing it needs an end date"));
        }
    }
    if let (Some(start), Some(end)) = (&permission.window_start, &permission.window_end) {
        if start > end {
            return Err(format!("the data window of {category} ends before it starts"));
        }
    }
    Ok(())
}

/// The seven permission names of 3.0.0 (D315). Each converts to categories
/// with the same reach (D339, spec section 4.9).
pub const LEGACY_PERMISSIONS: &[&str] = &[
    "read_workout_summaries",
    "read_workout_details",
    "read_gps_routes",
    "read_injury_illness_reports",
    "read_training_setup",
    "add_coach_notes",
    "add_programming",
];

fn permission(category: Category, detail: DetailLevel, operation: AccessOperation) -> CategoryPermission {
    CategoryPermission {
        category,
        detail,
        operations: vec![operation],
        window_start: None,
        window_end: None,
        ends_at: None,
    }
}

/// What one 3.0.0 permission name becomes, or `None` for an unknown name.
pub fn legacy_permission(name: &str) -> Option<Vec<CategoryPermission>> {
    use AccessOperation::{Add, Read};
    use Category as C;
    use DetailLevel::{Detail, Summary};
    Some(match name {
        "read_workout_summaries" => vec![permission(C::CompletedWorkouts, Summary, Read)],
        "read_workout_details" => {
            vec![permission(C::CompletedWorkouts, Summary, Read), permission(C::WorkoutStreams, Detail, Read)]
        }
        "read_gps_routes" => vec![permission(C::Location, Detail, Read)],
        "read_injury_illness_reports" => vec![permission(C::InjuryIllness, Detail, Read)],
        "read_training_setup" => vec![
            permission(C::PlannedWorkouts, Detail, Read),
            permission(C::GoalsAndEvents, Detail, Read),
            permission(C::TrainingPerformance, Detail, Read),
        ],
        "add_coach_notes" => vec![permission(C::CoachingNotes, Summary, Add)],
        "add_programming" => vec![
            permission(C::PlannedWorkouts, Detail, Add),
            permission(C::GoalsAndEvents, Detail, Add),
            permission(C::TrainingPerformance, Detail, Add),
        ],
        _ => return None,
    })
}

/// Merge category permissions: one entry per category, with the higher
/// level, every operation, the wider window, and the later end.
pub fn merge_permissions(permissions: impl IntoIterator<Item = CategoryPermission>) -> Vec<CategoryPermission> {
    let mut merged: Vec<CategoryPermission> = Vec::new();
    for permission in permissions {
        match merged.iter_mut().find(|known| known.category == permission.category) {
            None => merged.push(permission),
            Some(known) => {
                known.detail = known.detail.max(permission.detail);
                for operation in permission.operations {
                    if !known.operations.contains(&operation) {
                        known.operations.push(operation);
                    }
                }
                known.operations.sort();
                known.window_start = match (&known.window_start, permission.window_start) {
                    (Some(left), Some(right)) => Some(left.clone().min(right)),
                    _ => None,
                };
                known.window_end = match (&known.window_end, permission.window_end) {
                    (Some(left), Some(right)) => Some(left.clone().max(right)),
                    _ => None,
                };
                known.ends_at = match (&known.ends_at, permission.ends_at) {
                    (Some(left), Some(right)) => Some(left.clone().max(right)),
                    _ => None,
                };
            }
        }
    }
    merged.sort_by_key(|permission| permission.category);
    merged
}

/// The category permissions the 3.0.0 names convert to, merged.
pub fn convert_legacy(names: &[&str]) -> Result<Vec<CategoryPermission>, String> {
    let mut all = Vec::new();
    for name in names {
        all.extend(legacy_permission(name).ok_or_else(|| format!("{name} is not a permission"))?);
    }
    Ok(merge_permissions(all))
}

/// Whether `permissions` hold all of what `held` gives: each category at
/// least at that level, with every operation, with no narrower window or
/// earlier end.
pub fn holds(permissions: &[CategoryPermission], held: &[CategoryPermission]) -> bool {
    held.iter().all(|want| {
        permissions.iter().any(|have| {
            have.category == want.category
                && have.detail >= want.detail
                && want.operations.iter().all(|operation| have.operations.contains(operation))
                && have
                    .window_start
                    .as_deref()
                    .is_none_or(|start| want.window_start.as_deref().is_some_and(|w| w >= start))
                && have.window_end.as_deref().is_none_or(|end| want.window_end.as_deref().is_some_and(|w| w <= end))
                && have.ends_at.as_deref().is_none_or(|end| want.ends_at.as_deref().is_some_and(|w| w <= end))
        })
    })
}

/// The 3.0.0 names whose converted reach `permissions` fully hold, in
/// published order. The host lists them on a grant for older apps (D348).
pub fn legacy_names_held(permissions: &[CategoryPermission]) -> Vec<&'static str> {
    LEGACY_PERMISSIONS
        .iter()
        .copied()
        .filter(|name| legacy_permission(name).is_some_and(|wanted| holds(permissions, &wanted)))
        .collect()
}

/// The default permissions for a new coach: every category whose default
/// level is Allowed, at its highest Allowed level, to read (D339).
pub fn coach_defaults() -> Vec<CategoryPermission> {
    super::category::CATEGORIES
        .iter()
        .filter_map(|info| {
            let level = if info.detail == Some(SharingLevel::Allowed) {
                DetailLevel::Detail
            } else if info.summary == Some(SharingLevel::Allowed) {
                DetailLevel::Summary
            } else if info.category == Category::DataFreshness {
                DetailLevel::Status
            } else {
                return None;
            };
            Some(permission(info.category, level, AccessOperation::Read))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_legacy_name_converts_and_is_held_by_its_conversion() {
        for name in LEGACY_PERMISSIONS {
            let converted = convert_legacy(&[name]).unwrap();
            assert!(legacy_names_held(&converted).contains(name), "{name}");
        }
        let all = convert_legacy(LEGACY_PERMISSIONS).unwrap();
        assert_eq!(legacy_names_held(&all), LEGACY_PERMISSIONS);
    }

    #[test]
    fn private_categories_need_a_person_and_an_end() {
        let mut menstrual = permission(Category::MenstrualCycle, DetailLevel::Summary, AccessOperation::Read);
        assert!(check_permission(RecipientKind::Person, &menstrual).is_err());
        menstrual.ends_at = Some("2027-01-01T00:00:00.000Z".into());
        assert!(check_permission(RecipientKind::Person, &menstrual).is_ok());
        assert!(check_permission(RecipientKind::App, &menstrual).is_err());
        assert!(check_permission(RecipientKind::Service, &menstrual).is_err());
    }

    #[test]
    fn levels_a_category_lacks_are_refused() {
        let streams = permission(Category::WorkoutStreams, DetailLevel::Summary, AccessOperation::Read);
        assert!(check_permission(RecipientKind::Person, &streams).is_err());
        let identity = permission(Category::AccountIdentity, DetailLevel::Summary, AccessOperation::Read);
        assert!(check_permission(RecipientKind::Person, &identity).is_err());
    }
}
