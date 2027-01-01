//! Data categories and the one access filter (3.2.0, D339–D348).
//!
//! Every part of a record belongs to a data category. A permission names
//! categories, a level of detail, operations, a data window, and an end date.
//! The filter here is the only code that decides what a coach, an app, or a
//! service sees: the host, `ath`, and the phone library all call it. It has no
//! file, database, or network access (D312).
//!
//! - `category`: the categories and their default sharing levels.
//! - `classify`: which category each part of a record belongs to.
//! - `names`: the summary, score, and supplied-field names importers create.
//! - `permission`: what a permission says, and the 3.0.0 conversion.
//! - `filter`: the filter.
//! - `write`: which writes a recipient may make.
//! - `page`: the generated pages in `docs/reference/format/data-categories/`.

mod category;
mod classify;
mod filter;
pub mod names;
mod page;
mod permission;
mod write;

#[cfg(test)]
mod tests;

pub use category::{category_info, Category, CategoryGroup, CategoryInfo, DetailLevel, SharingLevel, CATEGORIES};
pub use classify::{
    derived_inputs, extension_class, field_rule, field_rules, is_derived, point_quantity_class, record_class,
    record_day, recording_class, report_type_class, series_quantity_class, source_summary_class, supplied_field_class,
    Class, FieldRule,
};
pub use filter::{filter_records, record_arrival, record_type_of, Filter, MemoryLookup, RecordLookup};
pub use page::{area_name, category_pages, group_title, CATEGORY_PAGES_FOLDER};
pub use permission::{
    check_permission, coach_defaults, convert_legacy, holds, is_private, legacy_names_held, legacy_permission,
    merge_permissions, AccessDescription, AccessOperation, CategoryPermission, RecipientKind, LEGACY_PERMISSIONS,
};
pub use write::{
    check_added_links, check_deletion, check_sent_shape, check_write, keep_unread_parts, COACH_RECORD_TYPES,
    SERVICE_RECORD_TYPES,
};
