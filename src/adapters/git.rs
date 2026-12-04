//! Repo sobre git: lista por ancestría y un worktree propio para no tocar el árbol del usuario.
use crate::ports::{PortError, Repo, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Git {
    root: PathBuf,
    worktree: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| PortError(format!("no se pudo ejecutar git: {e}")))?;
    if !out.status.success() {
        return Err(PortError(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

impl Git {
    pub fn open(dir: &Path) -> Result<Self> {
        let root = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?);
        let common = PathBuf::from(git(
            &root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?);
        Ok(Git {
            root,
            worktree: common.join("fbisect-worktree"),
        })
    }

    /// Directorio de metadatos de git, donde vive el diario.
    pub fn state_path(&self) -> Result<PathBuf> {
        Ok(PathBuf::from(git(
            &self.root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?)
        .join("fbisect.json"))
    }

    pub fn resolve(&self, rev: &str) -> Result<String> {
        git(
            &self.root,
            &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
        )
    }
}

impl Repo for Git {
    fn commits(&self, good: &str, bad: &str) -> Result<Vec<String>> {
        let g = self.resolve(good)?;
        let b = self.resolve(bad)?;
        let range = format!("{g}..{b}");
        let list = git(
            &self.root,
            &[
                "rev-list",
                "--reverse",
                "--first-parent",
                "--ancestry-path",
                &range,
            ],
        )?;
        let mut v = vec![g];
        v.extend(list.lines().map(str::to_string));
        if v.len() < 2 || v.last() != Some(&b) {
            return Err(PortError(format!(
                "{bad} no desciende de {good} por la línea principal"
            )));
        }
        Ok(v)
    }

    fn subject(&self, sha: &str) -> Result<String> {
        git(&self.root, &["log", "-1", "--format=%s", sha])
    }

    fn prepare(&self, sha: &str) -> Result<PathBuf> {
        if self.worktree.join(".git").exists() {
            git(
                &self.worktree,
                &["checkout", "-q", "--force", "--detach", sha],
            )?;
            // Quita archivos no versionados que dejó la corrida anterior; conserva los ignorados (cachés de build).
            git(&self.worktree, &["clean", "-fdq"])?;
        } else {
            let wt = self.worktree.to_string_lossy().to_string();
            git(&self.root, &["worktree", "add", "-q", "--detach", &wt, sha])?;
        }
        Ok(self.worktree.clone())
    }

    fn cleanup(&self) -> Result<()> {
        if self.worktree.exists() {
            let wt = self.worktree.to_string_lossy().to_string();
            git(&self.root, &["worktree", "remove", "--force", &wt])?;
        }
        Ok(())
    }
}
