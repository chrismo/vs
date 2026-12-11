use vs::profile::{PresenterKind, Profile};

fn parse(name: &str) -> Profile {
    let path = format!("{}/profiles/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
        .unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn ticket_profile_keeps_the_existing_store() {
    let p = parse("ticket");
    assert!(matches!(p.presenter, PresenterKind::Json));
    assert_eq!(p.store, "ticket-sort/comparisons");
    assert_eq!(p.items.id, "id");
}

#[test]
fn wallpaper_profile_reads_images_json() {
    let p = parse("wallpaper");
    assert!(matches!(p.presenter, PresenterKind::Image));
    assert_eq!(p.items.at.as_deref(), Some("images"));
    assert_eq!(p.items.id, "file");
    assert_eq!(p.items.image.as_deref(), Some("file"));
}

#[test]
fn an_unknown_key_is_an_error_not_ignored() {
    let err = serde_json::from_str::<Profile>(r#"{"items": {"deadline": ["due"]}}"#);
    assert!(err.is_err(), "a typo'd key must not be silently dropped");
}
