use std::cmp::Ordering;
use std::collections::HashSet;

use vs::item::ItemId;
use vs::knowledge::Knowledge;
use vs::report::{self, Ranked};
use vs::session::{Mode, Pair, Session, Side, Step, Verdict};
use vs::store::{Answer, JsonStore, MemStore, Store};

const NOW: &str = "2026-12-11T00:00:00Z";

fn id(s: &str) -> ItemId {
    ItemId(s.into())
}

fn ids(names: &[&str]) -> Vec<ItemId> {
    names.iter().map(|n| id(n)).collect()
}

fn ans(w: &str, l: &str, at: &str) -> Answer {
    Answer { winner: id(w), loser: id(l), at: at.into() }
}

fn order(r: &[Ranked]) -> Vec<String> {
    r.iter().map(|x| x.id.0.clone()).collect()
}

struct Run {
    ranked: Vec<Ranked>,
    asked: Vec<Pair>,
    recorded: Vec<Answer>,
}

/// Drives a session to the end, answering every question with `oracle` and
/// round-tripping the session through JSON after each answer, the way the step
/// API does between processes.
fn drive(mut s: Session, answers: &mut Vec<Answer>, oracle: impl Fn(&Pair) -> Verdict) -> Run {
    let mut asked = vec![];
    let mut recorded = vec![];
    loop {
        let mut k = Knowledge::build(&s.items, answers);
        let (step, out) = s.next(&mut k, NOW);
        answers.extend(out.record.iter().cloned());
        recorded.extend(out.record);
        match step {
            Step::Done(ranked) => return Run { ranked, asked, recorded },
            Step::Ask { pair, .. } => {
                assert!(!asked.contains(&pair), "asked {pair:?} twice");
                let out = s.answer(&pair, oracle(&pair), &mut k, NOW).unwrap();
                answers.extend(out.record.iter().cloned());
                recorded.extend(out.record);
                asked.push(pair);
            }
        }
        s = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    }
}

/// Lower number ranks first.
fn numeric(p: &Pair) -> Verdict {
    let n = |i: &ItemId| i.0.parse::<u32>().unwrap();
    Verdict::Prefer(if n(&p.left) < n(&p.right) { Side::Left } else { Side::Right })
}

fn shuffled(n: u32, seed: u64) -> Vec<ItemId> {
    let mut v: Vec<u32> = (1..=n).collect();
    let mut x = seed;
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
    v.into_iter().map(|n| ItemId(n.to_string())).collect()
}

// ── knowledge ───────────────────────────────────────────────────────────────

#[test]
fn knowledge_derives_across_a_chain() {
    let items = ids(&["A", "B", "C", "D"]);
    let k = Knowledge::build(&items, &[ans("A", "B", "1"), ans("B", "C", "1"), ans("C", "D", "1")]);
    assert_eq!(k.order(&id("A"), &id("D")), Some(Ordering::Less));
    assert_eq!(k.order(&id("D"), &id("A")), Some(Ordering::Greater));
    assert_eq!(k.beats(&id("A")), 3);
    assert_eq!((k.stats().stored, k.stats().implied), (3, 3));
}

#[test]
fn knowledge_knows_nothing_about_an_unmentioned_pair() {
    let items = ids(&["A", "B", "C"]);
    let k = Knowledge::build(&items, &[ans("A", "B", "1")]);
    assert_eq!(k.order(&id("A"), &id("C")), None);
}

#[test]
fn the_newest_answer_wins_a_contradiction() {
    let items = ids(&["A", "B", "C"]);
    let k = Knowledge::build(
        &items,
        &[
            ans("A", "B", "2026-07-01T00:00:00Z"),
            ans("B", "C", "2026-07-02T00:00:00Z"),
            ans("C", "A", "2026-07-28T00:00:00Z"),
        ],
    );
    assert_eq!(k.order(&id("C"), &id("A")), Some(Ordering::Less));
    assert_eq!(k.stats().dropped, 1);
    // A > B was the oldest edge in the cycle, so it yielded: B > C > A.
    assert_eq!(k.order(&id("B"), &id("A")), Some(Ordering::Less));
    assert_eq!(k.order(&id("B"), &id("C")), Some(Ordering::Less));
}

#[test]
fn answers_about_absent_items_are_ignored() {
    let items = ids(&["A", "B"]);
    let k = Knowledge::build(&items, &[ans("A", "Z", "1"), ans("Z", "B", "1")]);
    assert_eq!(k.order(&id("A"), &id("B")), None);
    assert_eq!(k.stats().stored, 0);
}

#[test]
fn learning_a_reversal_drops_what_contradicts_it() {
    let items = ids(&["A", "B", "C"]);
    let mut k = Knowledge::build(&items, &[ans("A", "B", "1"), ans("B", "C", "1")]);
    assert_eq!(k.order(&id("A"), &id("C")), Some(Ordering::Less));
    k.learn(&ans("C", "A", "2"));
    assert_eq!(k.order(&id("C"), &id("A")), Some(Ordering::Less));
}

// ── report ──────────────────────────────────────────────────────────────────

#[test]
fn report_orders_by_what_the_answers_prove() {
    let items = ids(&["C", "A", "B"]);
    let k = Knowledge::build(&items, &[ans("A", "B", "1"), ans("B", "C", "1")]);
    let r = report::from_knowledge(&items, &k, None);
    assert_eq!(order(&r), ["A", "B", "C"]);
    assert_eq!(r.iter().map(|x| x.rank).collect::<Vec<_>>(), [Some(1), Some(2), Some(3)]);
    assert_eq!(r[0].beats, 2);
}

#[test]
fn report_leaves_unseparated_rows_unranked() {
    let items = ids(&["A", "B", "C", "D"]);
    let k = Knowledge::build(&items, &[ans("A", "B", "1")]);
    let r = report::from_knowledge(&items, &k, None);
    assert_eq!(r[0].id, id("A"));
    assert!(r.iter().skip(1).all(|x| x.rank.is_none()), "{r:?}");
}

#[test]
fn report_respects_the_limit() {
    let items = ids(&["A", "B", "C"]);
    let k = Knowledge::build(&items, &[ans("A", "B", "1"), ans("B", "C", "1")]);
    assert_eq!(report::from_knowledge(&items, &k, Some(2)).len(), 2);
}

// ── store ───────────────────────────────────────────────────────────────────

fn tmp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vs-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("deep/store.json")
}

#[test]
fn the_store_keeps_the_bash_format() {
    let path = tmp("format");
    let mut s = JsonStore { path: path.clone() };
    s.record(&[ans("B", "A", "2026-07-01T00:00:00Z")]).unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["A|B"]["w"], "B");
    assert_eq!(v["A|B"]["at"], "2026-07-01T00:00:00Z");
    assert_eq!(s.answers().unwrap(), [ans("B", "A", "2026-07-01T00:00:00Z")]);
}

#[test]
fn the_store_merges_onto_what_is_there() {
    let path = tmp("merge");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"X|Y":{"w":"X","at":"1"},"A|B":{"w":"A","at":"1"}}"#).unwrap();
    let mut s = JsonStore { path };
    s.record(&[ans("B", "A", "2")]).unwrap();
    let mut got = s.answers().unwrap();
    got.sort_by(|a, b| a.winner.cmp(&b.winner));
    assert_eq!(got, [ans("B", "A", "2"), ans("X", "Y", "1")]);
}

#[test]
fn a_write_that_does_not_land_is_an_error() {
    let path = tmp("fail");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // A directory where the file should be.
    std::fs::create_dir_all(&path).unwrap();
    let mut s = JsonStore { path };
    assert!(s.record(&[ans("A", "B", "1")]).is_err());
}

#[test]
fn an_unreadable_store_is_an_error_not_an_empty_one() {
    let path = tmp("corrupt");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "not json").unwrap();
    let mut s = JsonStore { path: path.clone() };
    assert!(s.answers().is_err());
    assert!(s.record(&[ans("A", "B", "1")]).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
}

#[test]
fn forget_drops_every_answer_mentioning_an_id_and_backs_up() {
    let path = tmp("forget");
    let mut s = JsonStore { path: path.clone() };
    s.record(&[ans("A", "B", "1"), ans("A", "C", "1"), ans("B", "C", "1")]).unwrap();
    assert_eq!(s.forget(&[id("A")]).unwrap(), 2);
    assert_eq!(s.answers().unwrap(), [ans("B", "C", "1")]);
    let bak = path.with_extension("json.bak");
    assert_eq!(JsonStore { path: bak }.answers().unwrap().len(), 3);
}

#[test]
fn a_missing_store_has_no_answers() {
    assert!(JsonStore { path: tmp("missing") }.answers().unwrap().is_empty());
}

#[test]
fn the_memory_store_round_trips() {
    let mut s = MemStore::default();
    s.record(&[ans("A", "B", "1")]).unwrap();
    assert_eq!(s.answers().unwrap().len(), 1);
}

// ── full ────────────────────────────────────────────────────────────────────

#[test]
fn full_sorts_and_never_asks_a_pair_twice() {
    for seed in 1..20 {
        let items = shuffled(12, seed);
        let s = Session::start(Mode::Full { top: None }, items.clone(), &Knowledge::build(&items, &[]), seed).unwrap();
        let run = drive(s, &mut vec![], numeric);
        let want: Vec<String> = (1..=12).map(|n| n.to_string()).collect();
        assert_eq!(order(&run.ranked), want);
        assert!(run.ranked.iter().all(|r| r.rank.is_some()));
    }
}

#[test]
fn full_top_ranks_only_the_head_and_asks_less() {
    let items = shuffled(30, 7);
    let k = Knowledge::build(&items, &[]);
    let top = drive(Session::start(Mode::Full { top: Some(3) }, items.clone(), &k, 7).unwrap(), &mut vec![], numeric);
    let all = drive(Session::start(Mode::Full { top: None }, items.clone(), &k, 7).unwrap(), &mut vec![], numeric);
    assert_eq!(order(&top.ranked)[..3], ["1", "2", "3"]);
    assert_eq!(top.ranked.iter().take(3).map(|r| r.rank).collect::<Vec<_>>(), [Some(1), Some(2), Some(3)]);
    let head: HashSet<_> = order(&top.ranked)[3..].iter().cloned().collect();
    assert_eq!(head.len(), 27, "the tail is the exact complement");
    assert!(top.asked.len() < all.asked.len());
    // Anything past the head that is ranked sits at its true position.
    for (i, r) in top.ranked.iter().enumerate() {
        if let Some(rank) = r.rank {
            assert_eq!(rank, i + 1);
            assert_eq!(r.id.0, (i + 1).to_string());
        }
    }
}

#[test]
fn a_store_that_knows_everything_asks_nothing() {
    let items = ids(&["1", "2", "3"]);
    let mut answers = vec![ans("1", "2", "1"), ans("2", "3", "1")];
    let k = Knowledge::build(&items, &answers);
    let run = drive(Session::start(Mode::Full { top: None }, items, &k, 1).unwrap(), &mut answers, numeric);
    assert!(run.asked.is_empty());
    assert!(run.recorded.is_empty(), "inferences are never recorded");
    assert_eq!(order(&run.ranked), ["1", "2", "3"]);
}

#[test]
fn a_single_item_needs_no_questions() {
    let items = ids(&["A"]);
    let run = drive(Session::start(Mode::Full { top: None }, items.clone(), &Knowledge::build(&items, &[]), 1).unwrap(), &mut vec![], numeric);
    assert_eq!(order(&run.ranked), ["A"]);
    assert_eq!(run.ranked[0].rank, Some(1));
}

#[test]
fn tops_settles_the_pivot_against_the_rest_of_the_pass() {
    let items = ids(&["1", "2", "3", "4", "5"]);
    let mut k = Knowledge::build(&items, &[]);
    let mut s = Session::start(Mode::Full { top: None }, items.clone(), &k, 3).unwrap();
    let Step::Ask { pair, .. } = s.next(&mut k, NOW).0 else { panic!() };
    let pivot = pair.right.clone();
    let out = s.answer(&pair, Verdict::Tops(Side::Right), &mut k, NOW).unwrap();
    assert_eq!(out.record, [Answer { winner: pivot.clone(), loser: pair.left.clone(), at: NOW.into() }]);
    let (step, out) = s.next(&mut k, NOW);
    // The other three met the pivot without being asked, and lost.
    assert_eq!(out.record.len(), 3);
    assert!(out.record.iter().all(|a| a.winner == pivot));
    if let Step::Ask { pair, .. } = step {
        assert_ne!(pair.right, pivot);
    }
}

#[test]
fn bottoms_on_the_left_only_settles_that_item() {
    let items = ids(&["1", "2", "3", "4"]);
    let mut k = Knowledge::build(&items, &[]);
    let mut s = Session::start(Mode::Full { top: None }, items.clone(), &k, 5).unwrap();
    let Step::Ask { pair, .. } = s.next(&mut k, NOW).0 else { panic!() };
    let out = s.answer(&pair, Verdict::Bottoms(Side::Left), &mut k, NOW).unwrap();
    assert_eq!(out.record[0].loser, pair.left);
    let (step, out) = s.next(&mut k, NOW);
    assert!(out.record.is_empty(), "the next left item is a different one");
    assert!(matches!(step, Step::Ask { .. }));
}

#[test]
fn either_flips_a_coin_and_records_it() {
    let items = ids(&["A", "B"]);
    let mut k = Knowledge::build(&items, &[]);
    let mut s = Session::start(Mode::Full { top: None }, items, &k, 9).unwrap();
    let Step::Ask { pair, .. } = s.next(&mut k, NOW).0 else { panic!() };
    let out = s.answer(&pair, Verdict::Either, &mut k, NOW).unwrap();
    let side = out.flip.expect("a coin flip says which way it went");
    let winner = if side == Side::Left { &pair.left } else { &pair.right };
    assert_eq!(&out.record[0].winner, winner);
}

#[test]
fn either_goes_both_ways_over_enough_seeds() {
    let mut seen = HashSet::new();
    for seed in 0..40 {
        let items = ids(&["A", "B"]);
        let mut k = Knowledge::build(&items, &[]);
        let mut s = Session::start(Mode::Full { top: None }, items, &k, seed).unwrap();
        let Step::Ask { pair, .. } = s.next(&mut k, NOW).0 else { panic!() };
        seen.insert(s.answer(&pair, Verdict::Either, &mut k, NOW).unwrap().flip);
    }
    assert_eq!(seen.len(), 2);
}

#[test]
fn an_answer_to_a_pair_that_is_not_pending_is_refused() {
    let items = ids(&["A", "B", "C"]);
    let mut k = Knowledge::build(&items, &[]);
    let mut s = Session::start(Mode::Full { top: None }, items, &k, 1).unwrap();
    let Step::Ask { pair, .. } = s.next(&mut k, NOW).0 else { panic!() };
    let stale = Pair { left: pair.right.clone(), right: id("nope") };
    assert!(s.answer(&stale, Verdict::Prefer(Side::Left), &mut k, NOW).is_err());
}

#[test]
fn asking_again_without_answering_returns_the_same_pair() {
    let items = ids(&["A", "B", "C"]);
    let mut k = Knowledge::build(&items, &[]);
    let mut s = Session::start(Mode::Full { top: None }, items, &k, 1).unwrap();
    let Step::Ask { pair: a, .. } = s.next(&mut k, NOW).0 else { panic!() };
    let Step::Ask { pair: b, .. } = s.next(&mut k, NOW).0 else { panic!() };
    assert_eq!(a, b);
}

// ── place ───────────────────────────────────────────────────────────────────

/// A > B > C in the store; D (and E) new.
fn place_store() -> Vec<Answer> {
    vec![ans("A", "B", "1"), ans("A", "C", "1"), ans("B", "C", "1")]
}

#[test]
fn place_refuses_without_stored_answers() {
    let items = ids(&["A", "B"]);
    let err = Session::start(Mode::Place { top: 10 }, items.clone(), &Knowledge::build(&items, &[]), 1).err().unwrap();
    assert!(err.to_string().contains("full"), "{err}");
}

#[test]
fn place_asks_one_question_for_a_newcomer_that_loses_the_cut() {
    let items = ids(&["A", "B", "C", "D"]);
    let mut answers = place_store();
    let k = Knowledge::build(&items, &answers);
    let s = Session::start(Mode::Place { top: 2 }, items, &k, 1).unwrap();
    assert_eq!(s.newcomers(), 1);
    let run = drive(s, &mut answers, |_| Verdict::Prefer(Side::Right));
    assert_eq!(run.asked, [Pair { left: id("D"), right: id("B") }]);
    // Below the whole head: B by the answer, A recorded so it is never asked.
    let k = Knowledge::build(&ids(&["A", "B", "C", "D"]), &answers);
    assert_eq!(k.order(&id("A"), &id("D")), Some(Ordering::Less));
    assert!(answers.contains(&ans("B", "D", NOW)));
    assert_eq!(order(&run.ranked)[..2], ["A", "B"]);
}

#[test]
fn place_tops_on_the_cut_settles_later_newcomers() {
    let items = ids(&["A", "B", "C", "D", "E"]);
    let mut answers = place_store();
    let k = Knowledge::build(&items, &answers);
    let s = Session::start(Mode::Place { top: 2 }, items, &k, 1).unwrap();
    let run = drive(s, &mut answers, |_| Verdict::Tops(Side::Right));
    assert_eq!(run.asked.len(), 1);
    assert!(answers.contains(&ans("B", "D", NOW)));
    assert!(answers.contains(&ans("B", "E", NOW)));
}

#[test]
fn place_puts_a_winning_newcomer_into_the_head() {
    let items = ids(&["A", "B", "C", "D"]);
    let mut answers = place_store();
    let k = Knowledge::build(&items, &answers);
    let s = Session::start(Mode::Place { top: 2 }, items, &k, 1).unwrap();
    let run = drive(s, &mut answers, |_| Verdict::Prefer(Side::Left));
    assert_eq!(order(&run.ranked)[..2], ["D", "A"]);
    assert_eq!(run.ranked[0].rank, Some(1));
}

#[test]
fn place_with_no_newcomers_is_done_at_once() {
    let items = ids(&["A", "B", "C"]);
    let mut answers = place_store();
    let k = Knowledge::build(&items, &answers);
    let s = Session::start(Mode::Place { top: 2 }, items, &k, 1).unwrap();
    assert_eq!(s.newcomers(), 0);
    let run = drive(s, &mut answers, |_| panic!("asked"));
    assert_eq!(order(&run.ranked), ["A", "B"]);
}

#[test]
fn place_asks_at_most_one_question_per_losing_newcomer() {
    let head: Vec<String> = (0..12).map(|i| format!("R-{i:02}")).collect();
    let mut answers = vec![];
    for i in 0..12 {
        for j in i + 1..12 {
            answers.push(ans(&head[i], &head[j], "1"));
        }
    }
    let mut items: Vec<ItemId> = head.iter().map(|h| id(h)).collect();
    items.extend(ids(&["NEW-1", "NEW-2", "NEW-3"]));
    let k = Knowledge::build(&items, &answers);
    let s = Session::start(Mode::Place { top: 5 }, items, &k, 1).unwrap();
    let run = drive(s, &mut answers, |_| Verdict::Prefer(Side::Right));
    assert_eq!(run.asked.len(), 3);
}

// ── rebase ──────────────────────────────────────────────────────────────────

#[test]
fn covers_is_about_the_same_set_of_items() {
    let items = ids(&["A", "B", "C"]);
    let s = Session::start(Mode::Full { top: None }, items, &Knowledge::build(&ids(&["A"]), &[]), 1).unwrap();
    assert!(s.covers(&ids(&["C", "B", "A"])));
    assert!(!s.covers(&ids(&["A", "B"])));
}

#[test]
fn a_rebased_place_keeps_an_unfinished_newcomer_new() {
    let items = ids(&["A", "B", "N"]);
    let mut answers = vec![ans("A", "B", "1")];
    let mut k = Knowledge::build(&items, &answers);
    let mut s = Session::start(Mode::Place { top: 2 }, items, &k, 1).unwrap();
    let Step::Ask { pair, .. } = s.next(&mut k, NOW).0 else { panic!() };
    answers.extend(s.answer(&pair, Verdict::Prefer(Side::Left), &mut k, NOW).unwrap().record);

    // M shows up in the next run's input.
    let items = ids(&["A", "B", "N", "M"]);
    let k = Knowledge::build(&items, &answers);
    let s = s.rebase(items, &k).unwrap();
    assert_eq!(s.newcomers(), 2);
    let run = drive(s, &mut answers, |_| Verdict::Prefer(Side::Right));
    assert!(run.asked.contains(&Pair { left: id("N"), right: id("A") }));
}
