use clap::{Args, Parser, Subcommand};
use flaky_bisect::adapters::git::Git;
use flaky_bisect::adapters::journal::JsonJournal;
use flaky_bisect::adapters::shell::Shell;
use flaky_bisect::app::{bisect, Progress, Request};
use flaky_bisect::domain::posterior::Outcome;
use flaky_bisect::domain::session::Config;
use flaky_bisect::domain::sim::{compare, SimSpec};
use flaky_bisect::ports::Repo;
use std::process::ExitCode;
use std::time::Duration;

/// git bisect para tests intermitentes: posterior bayesiana sobre el commit culpable.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Busca el commit que introdujo la falla intermitente.
    ///
    /// Ejemplo: fbisect run --good v1.4.0 --bad main --fail-rate 0.3 -- cargo test -q flaky_case
    Run(RunArgs),
    /// Compara fbisect con bisect de reintentos fijos en un repo simulado.
    Simulate(SimArgs),
}

#[derive(Args)]
struct Common {
    /// Probabilidad mínima del culpable para terminar
    #[arg(long, default_value_t = 0.95)]
    confidence: f64,
    /// Probabilidad de que la prueba falle en un commit bueno (falsos rojos)
    #[arg(long, default_value_t = 0.001)]
    good_fail_rate: f64,
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct RunArgs {
    #[arg(long)]
    good: String,
    #[arg(long, default_value = "HEAD")]
    bad: String,
    /// Tasa de falla en commits malos, si se conoce (si dudás, usá un valor bajo); sin esto se estima
    #[arg(long)]
    fail_rate: Option<f64>,
    /// Máximo de corridas
    #[arg(long, default_value_t = 300)]
    max_runs: usize,
    /// Segundos máximos por corrida; excederlos cuenta como falla
    #[arg(long)]
    timeout: Option<u64>,
    /// Ignorar el diario y empezar de cero
    #[arg(long)]
    fresh: bool,
    /// No borrar el worktree al terminar
    #[arg(long)]
    keep_worktree: bool,
    /// Mostrar la salida de la prueba
    #[arg(long)]
    verbose: bool,
    #[command(flatten)]
    common: Common,
    /// Comando de prueba (después de --)
    #[arg(last = true, required = true)]
    command: Vec<String>,
}

#[derive(Args)]
struct SimArgs {
    #[arg(long, default_value_t = 500)]
    commits: usize,
    /// Tasa real de falla en commits malos
    #[arg(long, default_value_t = 0.3)]
    fail_rate: f64,
    /// Darle a fbisect la tasa real (como si viniera del historial de CI)
    #[arg(long)]
    known_rate: bool,
    #[arg(long, default_value_t = 400)]
    trials: usize,
    #[arg(long, value_delimiter = ',', default_value = "10,13,15")]
    retries: Vec<usize>,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    #[command(flatten)]
    common: Common,
}

fn check_prob(name: &str, x: f64) -> Result<(), String> {
    if (0.0..=1.0).contains(&x) {
        Ok(())
    } else {
        Err(format!("{name} debe estar entre 0 y 1"))
    }
}

fn label(o: Outcome) -> &'static str {
    match o {
        Outcome::Fail => "falla",
        Outcome::Pass => "pasa",
        Outcome::Skip => "omitido",
    }
}

fn run(a: RunArgs) -> Result<ExitCode, String> {
    check_prob("--confidence", a.common.confidence)?;
    check_prob("--good-fail-rate", a.common.good_fail_rate)?;
    if let Some(r) = a.fail_rate {
        if !(r > a.common.good_fail_rate && r <= 1.0) {
            return Err("--fail-rate debe ser mayor que --good-fail-rate y como máximo 1".into());
        }
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let repo = Git::open(&cwd).map_err(|e| e.to_string())?;
    let journal = JsonJournal(repo.state_path().map_err(|e| e.to_string())?);
    let runner = Shell {
        command: a.command.join(" "),
        timeout: a.timeout.map(Duration::from_secs),
        quiet: !a.verbose,
    };
    let cfg = Config {
        confidence: a.common.confidence,
        max_runs: a.max_runs,
        good_fail_rate: a.common.good_fail_rate,
        fail_rate: a.fail_rate,
    };
    let mut progress = |p: &Progress| {
        eprintln!(
            "[{:>3}] {} {:<7} → mejor {} ({:.0} %)",
            p.run,
            &p.sha[..10],
            label(p.outcome),
            &p.best_sha[..10],
            p.best_probability * 100.0
        );
    };
    let req = Request {
        good: &a.good,
        bad: &a.bad,
        cfg,
        fresh: a.fresh,
    };
    let result = bisect(&repo, &runner, &journal, &req, &mut progress);
    if !a.keep_worktree {
        repo.cleanup().map_err(|e| e.to_string())?;
    }
    let r = result.map_err(|e| e.to_string())?;
    if a.common.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
        );
    } else {
        let head = if r.status == "found" {
            "culpable"
        } else {
            "presupuesto agotado; mejor candidato"
        };
        println!("{head}: {} {}", &r.culprit.sha[..12], r.culprit.subject);
        println!(
            "P = {:.1} % tras {} corridas ({} retomadas) sobre {} commits; tasa de falla {} {:.2}",
            r.culprit.probability * 100.0,
            r.runs,
            r.resumed_runs,
            r.commits,
            if a.fail_rate.is_some() {
                "dada"
            } else {
                "estimada"
            },
            r.rate_estimate
        );
        for c in &r.candidates[1..] {
            println!(
                "  también: {} {:>5.1} %  {}",
                &c.sha[..12],
                c.probability * 100.0,
                c.subject
            );
        }
    }
    Ok(if r.status == "found" {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(3)
    })
}

fn simulate(a: SimArgs) -> Result<ExitCode, String> {
    check_prob("--fail-rate", a.fail_rate)?;
    check_prob("--confidence", a.common.confidence)?;
    check_prob("--good-fail-rate", a.common.good_fail_rate)?;
    if a.commits < 2 || a.trials == 0 {
        return Err("hacen falta --commits ≥ 2 y --trials ≥ 1".into());
    }
    let spec = SimSpec {
        commits: a.commits,
        fail_rate: a.fail_rate,
        good_fail_rate: a.common.good_fail_rate,
        trials: a.trials,
        seed: a.seed,
    };
    let cfg = Config {
        confidence: a.common.confidence,
        good_fail_rate: a.common.good_fail_rate.max(0.001),
        fail_rate: a.known_rate.then_some(a.fail_rate),
        ..Config::default()
    };
    let res = compare(spec, cfg, &a.retries);
    if a.common.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "{:<28} {:>8} {:>9} {:>5}",
            "estrategia", "acierto", "corridas", "p95"
        );
        for r in &res {
            println!(
                "{:<28} {:>7.1}% {:>9.1} {:>5}",
                r.strategy,
                r.accuracy * 100.0,
                r.mean_runs,
                r.p95_runs
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let out = match Cli::parse().cmd {
        Cmd::Run(a) => run(a),
        Cmd::Simulate(a) => simulate(a),
    };
    out.unwrap_or_else(|e| {
        eprintln!("error: {e}");
        ExitCode::from(1)
    })
}
