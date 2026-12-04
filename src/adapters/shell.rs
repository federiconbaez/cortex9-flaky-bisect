//! Runner: `sh -c CMD` en el worktree. 0 pasa, 125 omite (como `git bisect run`), otro código falla.
use crate::domain::posterior::Outcome;
use crate::ports::{PortError, Result, Runner};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Shell {
    pub command: String,
    /// Una corrida que excede el tiempo cuenta como falla.
    pub timeout: Option<Duration>,
    pub quiet: bool,
}

impl Runner for Shell {
    fn run(&self, dir: &Path, sha: &str) -> Result<Outcome> {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(&self.command)
            .current_dir(dir)
            .env("FBISECT_COMMIT", sha);
        if self.quiet {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| PortError(format!("no se pudo ejecutar la prueba: {e}")))?;
        let start = Instant::now();
        let status = loop {
            if let Some(st) = child.try_wait().map_err(|e| PortError(e.to_string()))? {
                break st;
            }
            if self.timeout.is_some_and(|t| start.elapsed() > t) {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(Outcome::Fail);
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        Ok(match status.code() {
            Some(0) => Outcome::Pass,
            Some(125) => Outcome::Skip,
            _ => Outcome::Fail,
        })
    }
}
