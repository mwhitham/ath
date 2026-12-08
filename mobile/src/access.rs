//! Data categories and permissions, for an app that asks a host for access
//! (D339, D343, D363).
//!
//! An app that is not a main app reads and writes only the categories the
//! athlete approved. These calls give the app the published category list,
//! so it can show what it asks for, and turn permissions into the host's JSON
//! and back. The rules stay in the core; the host checks every request again.

use athleticstandard_core::access::{
    AccessDescription, Category, CategoryGroup, CategoryPermission, RecipientKind, SharingLevel, CATEGORIES,
};
use athleticstandard_core::json;
use athleticstandard_core::model::schema;

use crate::error::AthleticStandardError;
use crate::validate::parse_json;

/// One data category as the published list describes it (D339).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CategoryDescription {
    /// The category.
    pub category: Category,
    /// The group it is listed under.
    pub group: CategoryGroup,
    /// What it covers, in one sentence.
    pub covers: String,
    /// What it reveals about the athlete, for a restricted or private
    /// category: the line to show before the athlete confirms it.
    pub reveals: Option<String>,
    /// How its summary is offered by default, or `None` when it has no
    /// summary level.
    pub summary: Option<SharingLevel>,
    /// How its detail is offered by default, or `None` when it has no detail
    /// level.
    pub detail: Option<SharingLevel>,
}

/// Every data category, in published order, as `ath`'s `access.categories`
/// lists them. A category whose summary or detail is `private` is never
/// offered to an app.
#[uniffi::export]
pub fn data_categories() -> Vec<CategoryDescription> {
    CATEGORIES
        .iter()
        .map(|info| CategoryDescription {
            category: info.category,
            group: info.group,
            covers: info.covers.to_string(),
            reveals: info.reveals.map(str::to_string),
            summary: info.summary,
            detail: info.detail,
        })
        .collect()
}

/// The stored name of a category, such as `daily_heart`.
#[uniffi::export]
pub fn category_name(category: Category) -> String {
    category.as_str().to_string()
}

/// The category a stored name names, or `None` for an unknown name.
#[uniffi::export]
pub fn category_from_name(name: String) -> Option<Category> {
    Category::parse(&name)
}

/// Category permissions from UTF-8 JSON: an array of permissions, as the
/// host's `access`, `requested`, and `permissions` fields hold them. Every
/// permission is checked against its shape.
#[uniffi::export]
pub fn category_permissions_from_json(json: Vec<u8>) -> Result<Vec<CategoryPermission>, AthleticStandardError> {
    Ok(schema::decode::<Vec<CategoryPermission>>(&parse_json(&json)?)?)
}

/// Category permissions as a UTF-8 JSON array, with each permission's fields
/// in published order.
#[uniffi::export]
pub fn category_permissions_to_json(permissions: Vec<CategoryPermission>) -> Vec<u8> {
    json::encode(&permissions).into_bytes()
}

/// Check permissions an app asks for, or an athlete approves for an app, with
/// the rules the host applies: each category once, a level the category has,
/// at least one operation, and no private category. Throws `Refused` with the
/// host's sentence for the first problem.
#[uniffi::export]
pub fn check_app_permissions(permissions: Vec<CategoryPermission>) -> Result<(), AthleticStandardError> {
    app_description(permissions).check().map_err(|detail| AthleticStandardError::Refused { detail })
}

/// The categories in `permissions` that the athlete must confirm before an
/// app gets them, in the order given (D345). Show each one's `reveals` line,
/// then pass the confirmed categories with the approval.
#[uniffi::export]
pub fn restricted_categories(permissions: Vec<CategoryPermission>) -> Vec<Category> {
    app_description(permissions).restricted_categories()
}

fn app_description(permissions: Vec<CategoryPermission>) -> AccessDescription {
    AccessDescription { recipient_kind: RecipientKind::App, permissions, ends_at: None, full: None, author_id: None }
}
