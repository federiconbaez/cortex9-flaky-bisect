//! Simulación determinista: bisección bayesiana contra `git bisect` con R reintentos por paso.
use super::posterior::Outcome;
use super::session::{Config, Session, Step};
use serde::Serialize;

/// SplitMix64: generador pequeño y reproducible, sin dependencias.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

/// Un test intermitente: en commits `>= culprit` falla con `fail_rate`; en los buenos, con `good_fail_rate`.
pub struct Flaky {
    pub culprit: usize,
    pub fail_rate: f64,
    pub good_fail_rate: f64,
}

impl Flaky {
    pub fn run(&self, commit: usize, rng: &mut Rng) -> Outcome {
        let p = if commit >= self.culprit {
            self.fail_rate
        } else {
            self.good_fail_rate
        };
        if rng.unit() < p {
            Outcome::Fail
        } else {
            Outcome::Pass
        }
    }
}

pub fn bayes(commits: usize, test: &Flaky, cfg: Config, rng: &mut Rng) -> (usize, usize) {
    let mut s = Session::new(commits, cfg);
    loop {
        match s.next() {
            Step::Test { commit } => {
                let o = test.run(commit, rng);
                s.record(commit, o);
            }
            Step::Found { commit, .. } | Step::Exhausted { commit, .. } => return (commit, s.runs),
        }
    }
}

/// `git bisect` clásico repitiendo cada paso hasta `retries` veces: malo apenas falla una vez.
pub fn bisect_retries(
    commits: usize,
    test: &Flaky,
    retries: usize,
    rng: &mut Rng,
) -> (usize, usize) {
    let (mut lo, mut hi, mut runs) = (0, commits - 1, 0);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        let mut bad = false;
        for _ in 0..retries {
            runs += 1;
            if test.run(mid, rng) == Outcome::Fail {
                bad = true;
                break;
            }
        }
        if bad {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (hi, runs)
}

#[derive(Clone, Debug, Serialize)]
pub struct StrategyResult {
    pub strategy: String,
    pub accuracy: f64,
    pub mean_runs: f64,
    pub p95_runs: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct SimSpec {
    pub commits: usize,
    pub fail_rate: f64,
    pub good_fail_rate: f64,
    pub trials: usize,
    pub seed: u64,
}

fn summarize(strategy: String, outcomes: &[(bool, usize)]) -> StrategyResult {
    let n = outcomes.len() as f64;
    let mut runs: Vec<usize> = outcomes.iter().map(|o| o.1).collect();
    runs.sort_unstable();
    StrategyResult {
        strategy,
        accuracy: outcomes.iter().filter(|o| o.0).count() as f64 / n,
        mean_runs: runs.iter().sum::<usize>() as f64 / n,
        p95_runs: runs[((runs.len() as f64 * 0.95).ceil() as usize).saturating_sub(1)],
    }
}

/// Corre las mismas pruebas (mismo culpable por ensayo) para la estrategia bayesiana y cada R de reintentos.
pub fn compare(spec: SimSpec, cfg: Config, retries: &[usize]) -> Vec<StrategyResult> {
    let mut seeds = Rng(spec.seed);
    let trials: Vec<(usize, u64)> = (0..spec.trials)
        .map(|_| (1 + seeds.below(spec.commits - 1), seeds.next_u64()))
        .collect();
    let flaky = |culprit| Flaky {
        culprit,
        fail_rate: spec.fail_rate,
        good_fail_rate: spec.good_fail_rate,
    };
    let mut out = Vec::new();
    let res: Vec<(bool, usize)> = trials
        .iter()
        .map(|&(c, s)| {
            let (found, runs) = bayes(spec.commits, &flaky(c), cfg, &mut Rng(s));
            (found == c, runs)
        })
        .collect();
    out.push(summarize(
        format!("fbisect (confianza {})", cfg.confidence),
        &res,
    ));
    for &r in retries {
        let res: Vec<(bool, usize)> = trials
            .iter()
            .map(|&(c, s)| {
                let (found, runs) = bisect_retries(spec.commits, &flaky(c), r, &mut Rng(s));
                (found == c, runs)
            })
            .collect();
        out.push(summarize(format!("bisect ×{r} reintentos"), &res));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_test_needs_about_log2_runs() {
        let t = Flaky {
            culprit: 300,
            fail_rate: 1.0,
            good_fail_rate: 0.0,
        };
        let cfg = Config {
            good_fail_rate: 0.0,
            ..Config::default()
        };
        let (found, runs) = bayes(500, &t, cfg, &mut Rng(7));
        assert_eq!(found, 300);
        assert!(runs <= 25, "{runs}");
    }

    #[test]
    fn simulation_is_deterministic() {
        let spec = SimSpec {
            commits: 64,
            fail_rate: 0.5,
            good_fail_rate: 0.0,
            trials: 10,
            seed: 3,
        };
        let a = compare(spec, Config::default(), &[3]);
        let b = compare(spec, Config::default(), &[3]);
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }
}
