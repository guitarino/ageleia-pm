//! `ageleia-pm update`: refresh the copied SKILL.md and/or rebuild the
//! pre-commit hook(s).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::{config, hook, skill};

/// Run `update`. With no flags, both the skill copy and the hook are refreshed.
pub fn run(
    skill_flag: bool,
    hooks_flag: bool,
    cfg: &config::Config,
) -> Result<Vec<String>, String> {
    let config_dir = cfg
        .config_dir
        .clone()
        .ok_or_else(|| "no .ageleia-pm.json found - run `ageleia-pm init` first".to_string())?;
    let both = !skill_flag && !hooks_flag;
    let mut notices = Vec::new();

    if skill_flag || both {
        let written = skill::ensure(&config_dir)?;
        notices.push(if written {
            "wrote skill copy (SKILL.md)".to_string()
        } else {
            "skill copy already up to date - skipped".to_string()
        });
    }
    if hooks_flag || both {
        notices.extend(refresh_hooks(&cfg.root, &config_dir)?);
    }
    Ok(notices)
}

/// Rebuild the pre-commit hook in the PM root's repo; when the root has no
/// `.git` (root tracked in the main repo), fall back to the config directory's
/// repo. A foreign hook requires interactive confirmation.
fn refresh_hooks(root: &Path, config_dir: &Path) -> Result<Vec<String>, String> {
    let git_dir = match hook::git_dir(root) {
        Ok(dir) => dir,
        Err(_) => hook::git_dir(config_dir).map_err(|_| {
            "no git repository found for the pre-commit hook (neither the PM root nor the config directory is a git repo)".to_string()
        })?,
    };
    let hooks_dir = git_dir.join("hooks");
    let path = hooks_dir.join("pre-commit");
    if path.is_file() && !hook::is_ours(&path) {
        confirm_replacement(&path)?;
    }
    hook::write_hook(&hooks_dir)?;
    Ok(vec![format!(
        "refreshed pre-commit hook ({})",
        path.display()
    )])
}

/// Interactive y/N confirmation before replacing a foreign hook. Non-TTY runs
/// refuse (never silently overwrite or skip).
fn confirm_replacement(path: &Path) -> Result<(), String> {
    if !stdin_is_tty() {
        return Err(format!(
            "existing non-ageleia-pm hook at {} would be replaced, but stdin is not a terminal; re-run `update --hooks` interactively or remove the hook manually",
            path.display()
        ));
    }
    print!(
        "Replace existing hook {} with the ageleia-pm hook? [y/N] ",
        path.display()
    );
    std::io::stdout()
        .flush()
        .map_err(|e| format!("stdout error: {e}"))?;
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|e| format!("cannot read confirmation: {e}"))?;
    if should_replace(&answer) {
        Ok(())
    } else {
        Err(format!(
            "aborted: hook at {} was not replaced",
            path.display()
        ))
    }
}

/// Only an explicit yes (case-insensitive) replaces a foreign hook.
fn should_replace(answer: &str) -> bool {
    let trimmed = answer.trim();
    trimmed.eq_ignore_ascii_case("y") || trimmed.eq_ignore_ascii_case("yes")
}

/// Whether stdin is an interactive terminal. Uses `sh` (POSIX); on platforms
/// without `sh` it fails safe: treat as non-TTY so foreign hooks are refused
/// rather than silently overwritten.
fn stdin_is_tty() -> bool {
    Command::new("sh")
        .arg("-c")
        .arg("test -t 0")
        .stdin(Stdio::inherit())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ageleia-pm-update-{name}"));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git_repo(name: &str) -> PathBuf {
        let dir = temp(name);
        Command::new("git")
            .arg("-C")
            .arg(&dir)
            .arg("init")
            .arg("-q")
            .output()
            .unwrap();
        dir
    }

    fn cfg(root: &Path, config_dir: &Path) -> config::Config {
        config::Config {
            root: root.to_path_buf(),
            number_pad: config::DEFAULT_NUMBER_PAD,
            config_dir: Some(config_dir.to_path_buf()),
        }
    }

    #[test]
    fn missing_config_errors() {
        let dir = temp("no-config");
        let c = config::Config {
            root: dir,
            number_pad: 4,
            config_dir: None,
        };
        let err = run(false, false, &c).unwrap_err();
        assert!(err.contains("run `ageleia-pm init` first"), "{err}");
    }

    #[test]
    fn default_updates_both() {
        let dir = git_repo("both");
        fs::create_dir_all(dir.join(".agents/skills/project-management")).unwrap();
        fs::write(dir.join(skill::SKILL_REL_PATH), "stale content").unwrap();
        let notices = run(false, false, &cfg(&dir, &dir)).unwrap();
        assert!(notices.iter().any(|n| n.contains("wrote skill copy")));
        assert!(
            notices
                .iter()
                .any(|n| n.contains("refreshed pre-commit hook"))
        );
        assert_eq!(
            fs::read_to_string(dir.join(skill::SKILL_REL_PATH)).unwrap(),
            skill::SKILL_MD
        );
        assert!(hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn skill_only_leaves_foreign_hook_alone() {
        let dir = git_repo("skill-only");
        fs::create_dir_all(dir.join(".git/hooks")).unwrap();
        fs::write(dir.join(".git/hooks/pre-commit"), "#!/bin/sh\nexit 0\n").unwrap();
        let notices = run(true, false, &cfg(&dir, &dir)).unwrap();
        assert!(notices.iter().any(|n| n.contains("skill copy")));
        assert!(!hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn hooks_only_refreshes_own_hook() {
        let dir = git_repo("hooks-only");
        hook::write_hook(&dir.join(".git/hooks")).unwrap();
        let notices = run(false, true, &cfg(&dir, &dir)).unwrap();
        assert!(
            notices
                .iter()
                .any(|n| n.contains("refreshed pre-commit hook"))
        );
        assert!(hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn foreign_hook_noninteractive_is_refused_and_untouched() {
        let dir = git_repo("foreign");
        fs::create_dir_all(dir.join(".git/hooks")).unwrap();
        fs::write(dir.join(".git/hooks/pre-commit"), "#!/bin/sh\nexit 0\n").unwrap();
        let err = run(false, true, &cfg(&dir, &dir)).unwrap_err();
        assert!(err.contains("not a terminal"), "{err}");
        assert!(!hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn falls_back_to_config_dir_repo() {
        // PM root without its own .git: the hook goes into the config dir's repo.
        let base = git_repo("fallback");
        let pm = base.join("pm");
        fs::create_dir_all(pm.join("In-Progress")).unwrap();
        let notices = run(false, true, &cfg(&pm, &base)).unwrap();
        assert!(
            notices
                .iter()
                .any(|n| n.contains("refreshed pre-commit hook"))
        );
        assert!(hook::is_ours(&base.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn no_git_repo_anywhere_errors() {
        let dir = temp("no-repo"); // deliberately not a git repo
        let err = run(false, true, &cfg(&dir, &dir)).unwrap_err();
        assert!(err.contains("no git repository found"), "{err}");
    }

    #[test]
    fn second_run_settles_up_to_date() {
        let dir = git_repo("settled");
        run(false, false, &cfg(&dir, &dir)).unwrap();
        let notices = run(false, false, &cfg(&dir, &dir)).unwrap();
        assert!(
            notices
                .iter()
                .any(|n| n.contains("skill copy already up to date")),
            "{notices:?}"
        );
        assert!(
            notices
                .iter()
                .any(|n| n.contains("refreshed pre-commit hook"))
        );
        assert_eq!(
            fs::read_to_string(dir.join(skill::SKILL_REL_PATH)).unwrap(),
            skill::SKILL_MD
        );
        assert!(hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn confirmation_requires_explicit_yes() {
        for yes in ["y", "Y", "yes", "YES", "  y  "] {
            assert!(should_replace(yes), "{yes:?}");
        }
        for no in ["n", "no", "", "maybe", "yep", " yeah "] {
            assert!(!should_replace(no), "{no:?}");
        }
    }
}
