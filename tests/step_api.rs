//! `--next` and `compare` across separate processes, the way an agent uses them.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("vs-step-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn path(&self, f: &str) -> PathBuf {
        self.0.join(f)
    }
}

fn vs(store: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_vs")).arg("--store-file").arg(store).args(args).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into())
}

fn next(store: &Path, items: &Path) -> Value {
    let (ok, out, err) = vs(store, &["place", "--top", "2", "--next", "--json", "-f", items.to_str().unwrap()]);
    assert!(ok, "{err}");
    serde_json::from_str(&out).unwrap()
}

fn pair(v: &Value) -> (String, String) {
    (v["pair"]["left"]["id"].as_str().unwrap().into(), v["pair"]["right"]["id"].as_str().unwrap().into())
}

#[test]
fn an_agent_places_a_newcomer_one_process_at_a_time() {
    let d = Dir::new("place");
    let store = d.path("s.json");
    std::fs::write(&store, r#"{"A|B":{"w":"A","at":"2026-07-01T00:00:00Z"}}"#).unwrap();
    let items = d.path("items.json");
    std::fs::write(&items, r#"[{"id":"A","title":"a"},{"id":"B","title":"b"},{"id":"N","title":"n"}]"#).unwrap();

    assert_eq!(pair(&next(&store, &items)), ("N".into(), "B".into()));
    // Same pair until it is answered.
    assert_eq!(pair(&next(&store, &items)), ("N".into(), "B".into()));
    // Either order names the pair.
    assert!(vs(&store, &["compare", "B", "N", "--winner", "N"]).0);

    let (ok, _, err) = vs(&store, &["compare", "N", "B", "--winner", "N"]);
    assert!(!ok, "a pair that is no longer pending is refused");
    assert!(err.contains("not the pending pair"), "{err}");

    assert_eq!(pair(&next(&store, &items)), ("N".into(), "A".into()));
    let (ok, _, err) = vs(&store, &["compare", "N", "A", "--winner", "Z"]);
    assert!(!ok && err.contains("neither"), "{err}");
    assert!(vs(&store, &["compare", "N", "A", "--winner", "A"]).0);

    let done = next(&store, &items);
    assert_eq!(done["done"], true);
    let ranked: Vec<(&str, Option<u64>)> =
        done["ranked"].as_array().unwrap().iter().map(|r| (r["id"].as_str().unwrap(), r["rank"].as_u64())).collect();
    assert_eq!(ranked, [("A", Some(1)), ("N", Some(2))]);
    assert!(!store.with_extension("session.json").exists(), "a finished run leaves no session");
}

#[test]
fn compare_without_a_run_in_progress_says_how_to_start_one() {
    let d = Dir::new("none");
    let (ok, _, err) = vs(&d.path("s.json"), &["compare", "A", "B", "--either"]);
    assert!(!ok);
    assert!(err.contains("--next"), "{err}");
}
