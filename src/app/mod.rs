//! Caso de uso: bisección reanudable que alterna entre el dominio (qué probar) y los puertos (probarlo).
use crate::domain::posterior::Outcome;
use crate::domain::session::{Config, Record, Session, Step};
use crate::ports::{Journal, Repo, Result, Runner};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    pub sha: String,
    pub subject: String,
    pub probability: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Tested {
    pub sha: String,
    pub fails: usize,
    pub passes: usize,
    pub skipped: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// `found` si se alcanzó la confianza pedida, `exhausted` si se agotó el presupuesto.
    pub status: &'static str,
    pub culprit: Candidate,
    pub candidates: Vec<Candidate>,
    pub runs: usize,
    pub resumed_runs: usize,
    pub rate_estimate: f64,
    pub commits: usize,
    pub tested: Vec<Tested>,
}

pub struct Progress<'a> {
    pub run: usize,
    pub sha: &'a str,
    pub outcome: Outcome,
    pub best_sha: &'a str,
    pub best_probability: f64,
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Qué bisecar: extremos, configuración del modelo y si se ignora el diario.
pub struct Request<'a> {
    pub good: &'a str,
    pub bad: &'a str,
    pub cfg: Config,
    pub fresh: bool,
}

pub fn bisect(
    repo: &dyn Repo,
    runner: &dyn Runner,
    journal: &dyn Journal,
    req: &Request,
    on_progress: &mut dyn FnMut(&Progress),
) -> Result<Report> {
    let cfg = req.cfg;
    let commits = repo.commits(req.good, req.bad)?;
    let mut rec = match journal.load()? {
        Some(r) if !req.fresh && r.commits == commits => r,
        _ => Record {
            good: commits[0].clone(),
            bad: commits[commits.len() - 1].clone(),
            commits: commits.clone(),
            observations: vec![],
        },
    };
    let mut s: Session = rec.replay(cfg);
    let resumed_runs = s.runs;
    let (status, best) = loop {
        match s.next() {
            Step::Found { commit, .. } => break ("found", commit),
            Step::Exhausted { commit, .. } => break ("exhausted", commit),
            Step::Test { commit } => {
                let sha = &commits[commit];
                let dir = repo.prepare(sha)?;
                let outcome = runner.run(&dir, sha)?;
                s.record(commit, outcome);
                rec.observations.push((sha.clone(), outcome));
                journal.save(&rec)?;
                let (b, p) = s.posterior.best();
                on_progress(&Progress {
                    run: s.runs,
                    sha,
                    outcome,
                    best_sha: &commits[b],
                    best_probability: p,
                });
            }
        }
    };
    let marg = s.posterior.marginal();
    let mut order: Vec<usize> = (1..commits.len()).collect();
    order.sort_by(|a, b| marg[*b].total_cmp(&marg[*a]).then(a.cmp(b)));
    let cand = |i: usize| -> Result<Candidate> {
        Ok(Candidate {
            sha: commits[i].clone(),
            subject: repo.subject(&commits[i])?,
            probability: round3(marg[i]),
        })
    };
    let candidates = order
        .iter()
        .take(3)
        .map(|&i| cand(i))
        .collect::<Result<Vec<_>>>()?;
    let tested = (0..commits.len())
        .filter(|&i| s.per_commit[i] != (0, 0) || s.skipped[i])
        .map(|i| Tested {
            sha: commits[i].clone(),
            fails: s.per_commit[i].0,
            passes: s.per_commit[i].1,
            skipped: s.skipped[i],
        })
        .collect();
    Ok(Report {
        status,
        culprit: cand(best)?,
        candidates,
        runs: s.runs,
        resumed_runs,
        rate_estimate: round3(s.posterior.rate_mean()),
        commits: commits.len(),
        tested,
    })
}
