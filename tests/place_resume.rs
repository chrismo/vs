use vs::item::ItemId;
use vs::knowledge::Knowledge;
use vs::session::{Mode, Pair, Session, Side, Step, Verdict};
use vs::store::Answer;

const NOW: &str = "2026-12-11T00:00:00Z";

fn id(s: &str) -> ItemId {
    ItemId(s.into())
}

/// Issue 26, bug 1. The store knows A > B; N is new; --top 2.
/// N beats the cut (B), then the run stops before N vs A is answered. The
/// next process must ask N vs A, not report N as placed.
#[test]
fn interrupted_place_resumes_the_insertion() {
    let items = vec![id("A"), id("B"), id("N")];
    let mut answers = vec![Answer { winner: id("A"), loser: id("B"), at: "2026-07-01T00:00:00Z".into() }];

    let mut k = Knowledge::build(&items, &answers);
    let mut s = Session::start(Mode::Place { top: 2 }, items.clone(), &k, 1).unwrap();
    let (step, _) = s.next(&mut k, NOW);
    let Step::Ask { pair, .. } = step else { panic!("expected the cut question") };
    assert_eq!(pair, Pair { left: id("N"), right: id("B") });
    answers.extend(s.answer(&pair, Verdict::Prefer(Side::Left), &mut k, NOW).unwrap().record);

    // A new process: the session comes back from its file, knowledge from the store.
    let mut s: Session = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    let mut k = Knowledge::build(&items, &answers);
    let (step, _) = s.next(&mut k, NOW);
    let Step::Ask { pair, .. } = step else { panic!("resumed session forgot N was mid-insertion") };
    assert_eq!(pair, Pair { left: id("N"), right: id("A") });
    s.answer(&pair, Verdict::Prefer(Side::Right), &mut k, NOW).unwrap();

    let (step, _) = s.next(&mut k, NOW);
    let Step::Done(ranked) = step else { panic!("expected the ranking") };
    assert_eq!((ranked[0].id.clone(), ranked[0].rank), (id("A"), Some(1)));
    assert_eq!((ranked[1].id.clone(), ranked[1].rank), (id("N"), Some(2)));
}
