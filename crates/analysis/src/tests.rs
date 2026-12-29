use super::*;
use Grade::*;

fn expectation(bp: u16) -> Option<Wdl> {
    let wins = bp / 10;
    let draws = (bp % 10) / 5;
    Some(Wdl::try_from([wins, draws, 1000 - wins - draws]).unwrap())
}

#[test]
fn v1_inclusive_boundaries_and_exact_top_identity() {
    assert_eq!(CLASSIFIER, "tempo-wdl-v1");
    let best = expectation(7000);
    for (loss_bp, grade) in [
        (0, Excellent),
        (200, Excellent),
        (205, Good),
        (500, Good),
        (505, Inaccuracy),
        (1000, Inaccuracy),
        (1005, Mistake),
        (2000, Mistake),
        (2005, Blunder),
        (7000, Blunder),
    ] {
        assert_eq!(
            classify(best, expectation(7000 - loss_bp), false),
            Assessment::Verified { grade, loss_bp }
        );
    }
    assert_eq!(
        classify(best, best, true),
        Assessment::Verified {
            grade: Best,
            loss_bp: 0
        }
    );
}

#[test]
fn missing_or_reversed_evidence() {
    let best = expectation(5000);
    assert_eq!(classify(None, None, true), Assessment::Unavailable);
    assert_eq!(classify(best, None, false), Assessment::Unavailable);
    assert_eq!(classify(None, best, false), Assessment::Unavailable);
    assert_eq!(
        classify(best, expectation(5200), false),
        Assessment::Verified {
            grade: Excellent,
            loss_bp: 0
        }
    );
    assert_eq!(
        classify(best, expectation(5205), false),
        Assessment::Uncertain
    );
}
