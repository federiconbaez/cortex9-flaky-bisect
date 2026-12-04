//! Punta a punta: repo git real de 40 commits; desde `c23` la prueba falla 4 de cada 10 corridas.
use std::path::{Path, PathBuf};
use std::process::Command;

fn sh(dir: &Path, cmd: &str) {
    let ok = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "{cmd}");
}

fn setup(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("fbisect-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let counter = base.join("counter");
    std::fs::write(&counter, "0").unwrap();
    sh(
        &repo,
        "git init -q -b main && git config user.email t@t && git config user.name t",
    );
    for i in 0..40 {
        let extra = if i == 23 {
            " && touch bug && git add bug"
        } else {
            ""
        };
        sh(
            &repo,
            &format!("echo {i} > n{extra} && git add n && git commit -qm c{i}"),
        );
    }
    sh(&repo, "git tag v0 HEAD~39");
    (repo, counter)
}

fn fbisect(repo: &Path, args: &[&str], counter: &Path) -> std::process::Output {
    let test = format!(
        "n=$(cat {c}); echo $((n+1)) > {c}; if [ -f bug ] && [ $(( (n*37+11) % 10 )) -lt 4 ]; then exit 1; fi",
        c = counter.display()
    );
    Command::new(env!("CARGO_BIN_EXE_fbisect"))
        .current_dir(repo)
        .args(args)
        .arg("--")
        .arg(test)
        .output()
        .unwrap()
}

#[test]
fn finds_culprit_resumes_and_leaves_the_tree_alone() {
    let (repo, counter) = setup("e2e");
    let head = || {
        String::from_utf8(
            Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&repo)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    };
    let before = head();

    let partial = fbisect(
        &repo,
        &[
            "run",
            "--good",
            "v0",
            "--fail-rate",
            "0.3",
            "--max-runs",
            "4",
            "--json",
        ],
        &counter,
    );
    assert_eq!(
        partial.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&partial.stderr)
    );

    let out = fbisect(
        &repo,
        &["run", "--good", "v0", "--fail-rate", "0.3", "--json"],
        &counter,
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["culprit"]["subject"], "c23");
    assert_eq!(v["status"], "found");
    assert_eq!(v["resumed_runs"], 4);
    assert!(v["culprit"]["probability"].as_f64().unwrap() >= 0.95);

    assert_eq!(head(), before, "el HEAD del usuario no cambia");
    assert!(
        !repo.join(".git/fbisect-worktree").exists(),
        "el worktree se borra al terminar"
    );
    assert!(repo.join(".git/fbisect.json").exists());
}

#[test]
fn bad_arguments_exit_with_1() {
    let (repo, counter) = setup("args");
    assert_eq!(
        fbisect(&repo, &["run", "--good", "noexiste"], &counter)
            .status
            .code(),
        Some(1)
    );
    assert_eq!(
        fbisect(
            &repo,
            &["run", "--good", "v0", "--fail-rate", "1.5"],
            &counter
        )
        .status
        .code(),
        Some(1)
    );
    assert_eq!(
        fbisect(&repo, &["run", "--good", "HEAD", "--bad", "v0"], &counter)
            .status
            .code(),
        Some(1)
    );
}
