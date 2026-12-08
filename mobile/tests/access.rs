//! The category list and the permission calls an app uses to ask a host for
//! access give the core's answers (D339, D343, D363).

use athleticstandard_core::access::{category_info, AccessOperation, Category, DetailLevel, CATEGORIES};
use athleticstandard_mobile::{
    category_from_name, category_name, category_permissions_from_json, category_permissions_to_json,
    check_app_permissions, data_categories, restricted_categories, AthleticStandardError,
};

const PERMISSIONS: &str = r#"[{"category":"completed_workouts","detail":"summary","operations":["read"]},{"category":"daily_recovery","detail":"detail","operations":["read","add"],"window_start":"2026-01-01","ends_at":"2027-01-01T00:00:00.000Z"}]"#;

#[test]
fn every_category_is_listed_once_in_published_order() {
    let listed = data_categories();
    assert_eq!(listed.len(), CATEGORIES.len());
    for (description, info) in listed.iter().zip(CATEGORIES) {
        assert_eq!(description.category, info.category);
        assert_eq!(description.group, info.group);
        assert_eq!(description.covers, info.covers);
        assert_eq!(description.reveals.as_deref(), info.reveals);
        assert_eq!((description.summary, description.detail), (info.summary, info.detail));
        assert_eq!(category_from_name(category_name(info.category)), Some(info.category));
    }
    assert_eq!(category_name(Category::DailyHeart), "daily_heart");
    assert_eq!(category_from_name("heart".into()), None);
}

#[test]
fn permissions_read_and_write_the_host_json_unchanged() {
    let permissions = category_permissions_from_json(PERMISSIONS.as_bytes().to_vec()).unwrap();
    assert_eq!(permissions.len(), 2);
    assert_eq!(permissions[0].category, Category::CompletedWorkouts);
    assert_eq!(permissions[1].detail, DetailLevel::Detail);
    assert_eq!(permissions[1].operations, vec![AccessOperation::Read, AccessOperation::Add]);
    assert_eq!(permissions[1].window_start.as_deref(), Some("2026-01-01"));
    assert_eq!(String::from_utf8(category_permissions_to_json(permissions)).unwrap(), PERMISSIONS);
}

#[test]
fn a_permission_with_an_unknown_category_is_invalid() {
    let unknown = PERMISSIONS.replace("completed_workouts", "heart");
    match category_permissions_from_json(unknown.into_bytes()).unwrap_err() {
        AthleticStandardError::Invalid { issues, .. } => assert_eq!(issues[0].path_text, "0.category"),
        other => panic!("expected an invalid permission, got {other:?}"),
    }
}

#[test]
fn restricted_categories_need_the_athletes_confirmation() {
    let permissions = category_permissions_from_json(PERMISSIONS.as_bytes().to_vec()).unwrap();
    // The summary of daily recovery is allowed; its detail is restricted.
    assert_eq!(restricted_categories(permissions.clone()), vec![Category::DailyRecovery]);
    assert!(category_info(Category::DailyRecovery).reveals.is_some());
    let summaries = permissions
        .into_iter()
        .map(|mut permission| {
            permission.detail = DetailLevel::Summary;
            permission
        })
        .collect();
    assert_eq!(restricted_categories(summaries), Vec::<Category>::new());
}

#[test]
fn an_app_is_never_offered_a_private_category() {
    let permissions = category_permissions_from_json(PERMISSIONS.as_bytes().to_vec()).unwrap();
    check_app_permissions(permissions.clone()).unwrap();

    let private = PERMISSIONS.replace("daily_recovery", "cardiac_medical");
    let refused = check_app_permissions(category_permissions_from_json(private.into_bytes()).unwrap());
    assert_eq!(
        refused,
        Err(AthleticStandardError::Refused {
            detail: "cardiac_medical is private and is never offered to an app or a service".into()
        })
    );

    let twice = vec![permissions[0].clone(), permissions[0].clone()];
    assert_eq!(
        check_app_permissions(twice),
        Err(AthleticStandardError::Refused { detail: "completed_workouts is listed twice".into() })
    );
}
