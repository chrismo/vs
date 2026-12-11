use std::path::PathBuf;

use serde_json::json;
use vs::item::{Item, ItemId};
use vs::present::{self, Source};
use vs::profile::{PresenterKind, Profile};
use vs::run::ansi;

fn parse(name: &str) -> Profile {
    let path = format!("{}/profiles/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn profile(json: &str) -> Profile {
    serde_json::from_str(json).unwrap()
}

fn load(p: &Profile, text: &str) -> Vec<Item> {
    present::build(p).unwrap().load(&Source { text: text.into(), base_dir: PathBuf::from("/in") }).unwrap()
}

fn item(data: serde_json::Value) -> Item {
    Item { id: ItemId(data["id"].as_str().unwrap_or("x").into()), data }
}

fn card(p: &Profile, data: serde_json::Value) -> String {
    std::env::set_var("VS_TODAY", "2026-07-27");
    ansi(&present::build(p).unwrap().lines(&item(data)), false)
}

#[test]
fn wallpaper_profile_reads_images_json() {
    let p = parse("wallpaper");
    assert!(matches!(p.presenter, PresenterKind::Image));
    let items = load(&p, r#"{"count": 1, "images": [{"file": "images/a.jpg", "title": "A"}]}"#);
    assert_eq!(items[0].id, ItemId("images/a.jpg".into()));
}

#[test]
fn an_unknown_key_is_an_error_not_ignored() {
    let err = serde_json::from_str::<Profile>(r#"{"items": {"deadline": ["due"]}}"#);
    assert!(err.is_err(), "a typo'd key must not be silently dropped");
}

#[test]
fn input_is_an_array_or_ndjson() {
    let p = Profile::default();
    assert_eq!(load(&p, r#"[{"id":"A"},{"id":"B"}]"#).len(), 2);
    assert_eq!(load(&p, "{\"id\":\"A\"}\n{\"id\":\"B\"}\n").len(), 2);
}

#[test]
fn a_numeric_id_is_an_id() {
    assert_eq!(load(&Profile::default(), r#"[{"id": 7}]"#)[0].id, ItemId("7".into()));
}

#[test]
fn an_item_without_an_id_is_an_error() {
    let err = present::build(&Profile::default())
        .unwrap()
        .load(&Source { text: r#"[{"title":"x"}]"#.into(), base_dir: PathBuf::new() })
        .err()
        .unwrap();
    assert!(err.to_string().contains("no `id`"), "{err}");
}

#[test]
fn the_card_shows_the_named_fields_in_order() {
    let p = profile(r#"{"items": {"fields": ["status", "labels"]}}"#);
    let c = card(&p, json!({"id": "A", "title": "alpha", "labels": ["x", "y"], "status": "Todo", "other": 1}));
    assert!(c.find("Todo").unwrap() < c.find("x, y").unwrap(), "{c}");
    assert!(!c.contains("Other"), "{c}");
}

#[test]
fn null_empty_and_missing_fields_read_as_a_dash() {
    let p = profile(r#"{"items": {"fields": ["a", "b", "c", "d"]}}"#);
    let c = card(&p, json!({"id": "A", "a": null, "b": "", "c": []}));
    assert_eq!(c.matches('—').count(), 4, "{c}");
}

#[test]
fn field_labels_can_be_named() {
    let p = profile(r#"{"items": {"fields": ["due", "sla"], "names": {"sla": "SLA"}}}"#);
    let c = card(&p, json!({"id": "A", "due": null, "sla": null}));
    assert!(c.contains("Due "), "{c}");
    assert!(c.contains("SLA "), "{c}");
}

#[test]
fn deadlines_count_down_and_flag_overdue() {
    let p = profile(r#"{"items": {"fields": ["due"], "deadlines": ["due"]}}"#);
    assert!(card(&p, json!({"id": "A", "due": "2026-08-01"})).contains("2026-08-01 (in 5d)"));
    assert!(card(&p, json!({"id": "A", "due": "2026-07-24T10:00:00Z"})).contains("2026-07-24 OVERDUE 3d"));
    assert!(card(&p, json!({"id": "A", "due": "2026-07-27"})).contains("DUE TODAY"));
    assert!(card(&p, json!({"id": "A", "due": "someday"})).contains("someday"));
}

#[test]
fn the_first_link_that_resolves_wins() {
    let p = profile(r#"{"items": {"links": ["{url}", "https://x.test/${VS_TEST_WS}/{id}", "{file}"]}}"#);
    let pr = present::build(&p).unwrap();
    std::env::remove_var("VS_TEST_WS");
    assert_eq!(pr.open_target(&item(json!({"id": "A", "url": "https://u.test"}))).as_deref(), Some("https://u.test"));
    assert_eq!(pr.open_target(&item(json!({"id": "A", "file": "a.jpg"}))).as_deref(), Some("./a.jpg"));
    assert_eq!(pr.open_target(&item(json!({"id": "A"}))), None);
    std::env::set_var("VS_TEST_WS", "acme");
    assert_eq!(pr.open_target(&item(json!({"id": "A"}))).as_deref(), Some("https://x.test/acme/A"));
}

#[test]
fn finished_is_an_exact_case_insensitive_match() {
    let p = profile(r#"{"items": {"finished": {"field": "status", "values": ["Done"]}}}"#);
    let pr = present::build(&p).unwrap();
    assert!(pr.finished(&item(json!({"id": "A", "status": "done"}))));
    assert!(!pr.finished(&item(json!({"id": "A", "status": "Almost Done"}))));
    assert!(!pr.finished(&item(json!({"id": "A"}))));
}

#[test]
fn the_image_presenter_needs_an_image_field() {
    assert!(present::build(&profile(r#"{"presenter": "image"}"#)).is_err());
}

#[test]
fn the_image_summary_gives_an_absolute_path() {
    let p = profile(r#"{"presenter": "image", "items": {"image": "file"}}"#);
    let mut pr = present::build(&p).unwrap();
    let items = pr.load(&Source { text: r#"[{"id": "A", "file": "pics/a.jpg"}]"#.into(), base_dir: PathBuf::from("/in") }).unwrap();
    assert_eq!(pr.summary(&items[0])["image"], "/in/pics/a.jpg");
}
