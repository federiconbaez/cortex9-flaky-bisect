//! Una bisección en curso: decide qué probar, registra resultados y sabe cuándo parar.
use super::posterior::{Outcome, Posterior};
use serde::Serialize;

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub confidence: f64,
    pub max_runs: usize,
    pub good_fail_rate: f64,
    /// Tasa de falla en commits malos, si se conoce (por ejemplo, del historial de CI).
    pub fail_rate: Option<f64>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            confidence: 0.95,
            max_runs: 300,
            good_fail_rate: 0.001,
            fail_rate: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum Step {
    Test { commit: usize },
    Found { commit: usize, probability: f64 },
    Exhausted { commit: usize, probability: f64 },
}

#[derive(Clone, Debug)]
pub struct Session {
    pub posterior: Posterior,
    pub cfg: Config,
    pub skipped: Vec<bool>,
    pub runs: usize,
    pub per_commit: Vec<(usize, usize)>,
}

impl Session {
    pub fn new(commits: usize, cfg: Config) -> Self {
        Session {
            posterior: Posterior::new(commits, cfg.good_fail_rate, cfg.fail_rate),
            cfg,
            skipped: vec![false; commits],
            runs: 0,
            per_commit: vec![(0, 0); commits],
        }
    }

    pub fn next(&self) -> Step {
        let (commit, probability) = self.posterior.best();
        if probability >= self.cfg.confidence {
            return Step::Found {
                commit,
                probability,
            };
        }
        if self.runs >= self.cfg.max_runs {
            return Step::Exhausted {
                commit,
                probability,
            };
        }
        match self.posterior.choose(&self.skipped) {
            Some(c) => Step::Test { commit: c },
            None => Step::Exhausted {
                commit,
                probability,
            },
        }
    }

    pub fn record(&mut self, commit: usize, outcome: Outcome) {
        match outcome {
            Outcome::Skip => self.skipped[commit] = true,
            Outcome::Fail => {
                self.per_commit[commit].0 += 1;
                self.runs += 1;
            }
            Outcome::Pass => {
                self.per_commit[commit].1 += 1;
                self.runs += 1;
            }
        }
        self.posterior.observe(commit, outcome);
    }
}

/// Estado persistible de una bisección: los extremos, la lista de commits y lo observado.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct Record {
    pub good: String,
    pub bad: String,
    pub commits: Vec<String>,
    pub observations: Vec<(String, super::posterior::Outcome)>,
}

impl Record {
    /// Reconstruye la sesión reaplicando las observaciones. Ignora las de commits ajenos a la lista.
    pub fn replay(&self, cfg: Config) -> Session {
        let mut s = Session::new(self.commits.len(), cfg);
        for (sha, o) in &self.observations {
            if let Some(i) = self.commits.iter().position(|c| c == sha) {
                s.record(i, *o);
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::posterior::Outcome;

    #[test]
    fn stops_when_confident_and_when_out_of_budget() {
        let cfg = Config {
            good_fail_rate: 0.0,
            max_runs: 3,
            ..Config::default()
        };
        let mut s = Session::new(3, cfg);
        s.record(1, Outcome::Fail);
        s.record(0, Outcome::Pass);
        assert_eq!(
            s.next(),
            Step::Found {
                commit: 1,
                probability: 1.0
            }
        );
        let mut t = Session::new(100, cfg);
        for _ in 0..3 {
            t.record(50, Outcome::Pass);
        }
        assert!(matches!(t.next(), Step::Exhausted { .. }));
    }

    #[test]
    fn replay_matches_live_session() {
        let rec = Record {
            good: "a".into(),
            bad: "d".into(),
            commits: vec!["a".into(), "b".into(), "c".into(), "d".into()],
            observations: vec![
                ("c".into(), Outcome::Fail),
                ("b".into(), Outcome::Pass),
                ("zz".into(), Outcome::Fail),
            ],
        };
        let s = rec.replay(Config::default());
        let mut live = Session::new(4, Config::default());
        live.record(2, Outcome::Fail);
        live.record(1, Outcome::Pass);
        assert_eq!(s.posterior.marginal(), live.posterior.marginal());
        assert_eq!(s.runs, 2);
    }
}
