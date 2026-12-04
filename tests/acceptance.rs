//! Aceptación sobre 500 commits simulados, con los mismos culpables y semillas para todas las estrategias.
use flaky_bisect::domain::session::Config;
use flaky_bisect::domain::sim::{compare, SimSpec, StrategyResult};

const RETRIES: [usize; 16] = [5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20];

fn table(title: &str, res: &[StrategyResult]) {
    eprintln!("{title}");
    for r in res {
        eprintln!(
            "  {:<28} acierto {:>5.1}%  corridas {:>6.1}  p95 {:>4}",
            r.strategy,
            r.accuracy * 100.0,
            r.mean_runs,
            r.p95_runs
        );
    }
}

fn spec(good_fail_rate: f64) -> SimSpec {
    SimSpec {
        commits: 500,
        fail_rate: 0.3,
        good_fail_rate,
        trials: 400,
        seed: 1,
    }
}

#[test]
fn known_rate_beats_the_cheapest_bisect_that_reaches_95() {
    let cfg = Config {
        fail_rate: Some(0.3),
        ..Config::default()
    };
    let res = compare(spec(0.0), cfg, &RETRIES);
    table("tasa conocida 0,3, sin falsos rojos", &res);
    let ours = &res[0];
    assert!(ours.accuracy >= 0.95);
    let cheapest = res[1..]
        .iter()
        .find(|r| r.accuracy >= 0.95)
        .expect("algún R llega a 95 %");
    assert!(
        ours.mean_runs < cheapest.mean_runs * 0.85,
        "{} vs {}",
        ours.mean_runs,
        cheapest.mean_runs
    );
}

#[test]
fn unknown_rate_reaches_95_with_higher_confidence() {
    let cfg = Config {
        confidence: 0.98,
        ..Config::default()
    };
    let res = compare(spec(0.0), cfg, &[]);
    table("tasa estimada, confianza 0,98", &res);
    assert!(res[0].accuracy >= 0.95);
}

#[test]
fn background_flakiness_breaks_bisect_but_not_fbisect() {
    let cfg = Config {
        fail_rate: Some(0.3),
        good_fail_rate: 0.02,
        ..Config::default()
    };
    let res = compare(spec(0.02), cfg, &RETRIES);
    table("2 % de falsos rojos en commits buenos", &res);
    assert!(res[0].accuracy >= 0.95);
    assert!(res[1..].iter().all(|r| r.accuracy < 0.6));
}
