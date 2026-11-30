use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use command::blocking::Command;
use serde::{Deserialize, Serialize};

/// Metadata for a single Git worktree in a local repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head_sha: String,
    pub is_main: bool,
    pub is_detached: bool,
    pub is_bare: bool,
    pub is_locked: bool,
    pub is_prunable: bool,
    pub staged_files: usize,
    pub unstaged_files: usize,
    pub untracked_files: usize,
    pub diff_added: usize,
    pub diff_deleted: usize,
}

impl WorktreeInfo {
    pub fn dirty_files(&self) -> usize {
        self.staged_files + self.unstaged_files + self.untracked_files
    }

    pub fn display_branch(&self) -> &str {
        if let Some(branch) = &self.branch {
            branch.as_str()
        } else if self.is_detached {
            "detached"
        } else if self.is_bare {
            "bare"
        } else {
            "unknown"
        }
    }

    pub fn short_sha(&self) -> &str {
        let len = self.head_sha.len().min(7);
        &self.head_sha[..len]
    }
}

/// Discovers the top-level Git repository directory containing `dir`.
pub fn discover_repo_root(dir: &Path) -> Result<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .with_context(|| format!("failed to run git rev-parse in {}", dir.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "{} is not inside a git repository: {}",
            dir.display(),
            stderr.trim()
        );
    }

    let root = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if root.is_empty() {
        bail!("git rev-parse returned empty path for {}", dir.display());
    }
    Ok(PathBuf::from(root))
}

/// Resolves the common (main) repository directory for any worktree or repo root.
pub fn discover_common_repo_root(dir: &Path) -> Result<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--git-common-dir"])
        .output()
        .with_context(|| format!("failed to resolve git common dir in {}", dir.display()))?;

    if !output.status.success() {
        return discover_repo_root(dir);
    }

    let common_raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let common_path = if Path::new(&common_raw).is_absolute() {
        PathBuf::from(common_raw)
    } else {
        dir.join(common_raw)
    };
    let canonical = std::fs::canonicalize(&common_path).unwrap_or(common_path);
    if canonical.file_name().is_some_and(|n| n == ".git")
        && let Some(parent) = canonical.parent()
    {
        return Ok(parent.to_path_buf());
    }
    discover_repo_root(dir)
}

/// Parses `git worktree list --porcelain` output into structured [`WorktreeInfo`] entries.
pub fn parse_worktree_porcelain(output: &str) -> Vec<WorktreeInfo> {
    let mut worktrees = Vec::new();
    let mut current: Option<WorktreeInfo> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim_end();
        if line.is_empty() {
            if let Some(wt) = current.take() {
                worktrees.push(wt);
            }
            continue;
        }

        if let Some(path_str) = line.strip_prefix("worktree ") {
            if let Some(wt) = current.take() {
                worktrees.push(wt);
            }
            let is_main = worktrees.is_empty();
            current = Some(WorktreeInfo {
                path: PathBuf::from(path_str),
                branch: None,
                head_sha: String::new(),
                is_main,
                is_detached: false,
                is_bare: false,
                is_locked: false,
                is_prunable: false,
                staged_files: 0,
                unstaged_files: 0,
                untracked_files: 0,
                diff_added: 0,
                diff_deleted: 0,
            });
            continue;
        }

        let Some(wt) = current.as_mut() else {
            continue;
        };

        if let Some(sha) = line.strip_prefix("HEAD ") {
            wt.head_sha = sha.to_string();
        } else if let Some(branch_ref) = line.strip_prefix("branch ") {
            let short = branch_ref
                .strip_prefix("refs/heads/")
                .unwrap_or(branch_ref)
                .to_string();
            wt.branch = Some(short);
        } else if line == "detached" {
            wt.is_detached = true;
        } else if line == "bare" {
            wt.is_bare = true;
        } else if line == "locked" || line.starts_with("locked ") {
            wt.is_locked = true;
        } else if line == "prunable" || line.starts_with("prunable ") {
            wt.is_prunable = true;
        }
    }

    if let Some(wt) = current.take() {
        worktrees.push(wt);
    }

    worktrees
}

/// Lists all Git worktrees for the repository containing `dir`, enriched with dirty/diff stats.
pub fn list_worktrees(dir: &Path) -> Result<Vec<WorktreeInfo>> {
    let repo_root = discover_repo_root(dir)?;
    let output = Command::new("git")
        .arg("-C")
        .arg(&repo_root)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .with_context(|| format!("failed to list git worktrees in {}", repo_root.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git worktree list failed: {}", stderr.trim());
    }

    let mut worktrees = parse_worktree_porcelain(&String::from_utf8_lossy(&output.stdout));
    for wt in &mut worktrees {
        if !wt.is_bare && wt.path.exists() {
            populate_git_stats(wt);
        }
    }
    Ok(worktrees)
}

fn populate_git_stats(wt: &mut WorktreeInfo) {
    if let Ok(status_out) = Command::new("git")
        .arg("-C")
        .arg(&wt.path)
        .args(["status", "--porcelain"])
        .output()
        && status_out.status.success()
    {
        let stdout = String::from_utf8_lossy(&status_out.stdout);
        for line in stdout.lines() {
            let bytes = line.as_bytes();
            if bytes.len() < 2 {
                continue;
            }
            if bytes[0] == b'?' && bytes[1] == b'?' {
                wt.untracked_files += 1;
            } else {
                if bytes[0] != b' ' && bytes[0] != b'?' {
                    wt.staged_files += 1;
                }
                if bytes[1] != b' ' && bytes[1] != b'?' {
                    wt.unstaged_files += 1;
                }
            }
        }
    }

    if let Ok(diff_out) = Command::new("git")
        .arg("-C")
        .arg(&wt.path)
        .args(["diff", "--numstat", "HEAD"])
        .output()
        && diff_out.status.success()
    {
        let stdout = String::from_utf8_lossy(&diff_out.stdout);
        for line in stdout.lines() {
            let mut parts = line.split('\t');
            if let (Some(a), Some(d)) = (parts.next(), parts.next()) {
                if let Ok(added) = a.parse::<usize>() {
                    wt.diff_added += added;
                }
                if let Ok(deleted) = d.parse::<usize>() {
                    wt.diff_deleted += deleted;
                }
            }
        }
    }
}

/// Converts a Git branch name into a safe single directory component.
pub fn sanitize_branch_dir_name(branch: &str) -> String {
    let mut out = String::with_capacity(branch.len());
    let mut prev_dash = false;
    for ch in branch.trim().chars() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.';
        if valid {
            out.push(ch);
            prev_dash = ch == '-';
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let cleaned = out.trim_matches(|c| c == '-' || c == '.');
    if cleaned.is_empty() || cleaned == ".." {
        "agent-worktree".to_string()
    } else {
        cleaned.replace("..", "-")
    }
}

/// Computes the default sibling worktree directory: `<parent>/<repo>-worktrees/<sanitized-branch>`.
pub fn default_worktree_path(repo_root: &Path, branch: &str) -> PathBuf {
    let common_root =
        discover_common_repo_root(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
    let repo_name = common_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo");
    let parent = common_root.parent().unwrap_or(&common_root);
    parent
        .join(format!("{repo_name}-worktrees"))
        .join(sanitize_branch_dir_name(branch))
}

fn branch_exists(repo_root: &Path, branch: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args([
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ])
        .status()
        .is_ok_and(|s| s.success())
}

/// Creates a new isolated Git worktree for running a local CLI agent.
///
/// If `branch` already exists locally, checks it out into the worktree; otherwise
/// creates a new branch with `-b <branch>` from `base_ref` (or `HEAD`).
pub fn create_worktree(
    repo_dir: &Path,
    branch: &str,
    base_ref: Option<&str>,
    custom_path: Option<&Path>,
) -> Result<WorktreeInfo> {
    let branch = branch.trim();
    if branch.is_empty() {
        bail!("branch name must not be empty");
    }

    let repo_root = discover_common_repo_root(repo_dir)?;
    let target_path = custom_path
        .map(PathBuf::from)
        .unwrap_or_else(|| default_worktree_path(&repo_root, branch));

    if target_path.exists() {
        bail!(
            "target worktree directory already exists: {}",
            target_path.display()
        );
    }

    if let Some(parent) = target_path.parent() {
        std::fs::create_dir_all(parent).with_context(|| {
            format!(
                "failed to create parent directory for worktree: {}",
                parent.display()
            )
        })?;
    }

    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(&repo_root).args(["worktree", "add"]);

    if branch_exists(&repo_root, branch) {
        cmd.arg(&target_path).arg(branch);
    } else {
        cmd.arg("-b").arg(branch).arg(&target_path);
        if let Some(base) = base_ref.filter(|b| !b.trim().is_empty()) {
            cmd.arg(base);
        }
    }

    let output = cmd.output().context("failed to execute git worktree add")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git worktree add failed: {}", stderr.trim());
    }

    let canonical_target = std::fs::canonicalize(&target_path).unwrap_or(target_path.clone());
    let worktrees = list_worktrees(&repo_root)?;
    worktrees
        .into_iter()
        .find(|wt| {
            let wt_canon = std::fs::canonicalize(&wt.path).unwrap_or_else(|_| wt.path.clone());
            wt_canon == canonical_target
        })
        .ok_or_else(|| {
            anyhow!(
                "worktree was created at {} but could not be found in git worktree list",
                target_path.display()
            )
        })
}

/// Safely removes a Git worktree. Refuses to remove the main worktree, and refuses
/// to remove a worktree with uncommitted changes unless `force` is `true`.
pub fn remove_worktree(repo_dir: &Path, worktree_path: &Path, force: bool) -> Result<()> {
    let repo_root = discover_common_repo_root(repo_dir)?;
    let canonical_target =
        std::fs::canonicalize(worktree_path).unwrap_or_else(|_| worktree_path.to_path_buf());

    let worktrees = list_worktrees(&repo_root)?;
    let matched = worktrees.iter().find(|wt| {
        let wt_canon = std::fs::canonicalize(&wt.path).unwrap_or_else(|_| wt.path.clone());
        wt_canon == canonical_target
    });

    if let Some(wt) = matched {
        if wt.is_main {
            bail!("cannot remove the main repository worktree");
        }
        if !force && wt.dirty_files() > 0 {
            bail!(
                "worktree {} has {} uncommitted file(s); pass force=true to remove anyway",
                wt.path.display(),
                wt.dirty_files()
            );
        }
    }

    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(&repo_root).args(["worktree", "remove"]);
    if force {
        cmd.arg("--force");
    }
    cmd.arg(worktree_path);

    let output = cmd
        .output()
        .context("failed to execute git worktree remove")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git worktree remove failed: {}", stderr.trim());
    }

    let _ = Command::new("git")
        .arg("-C")
        .arg(&repo_root)
        .args(["worktree", "prune"])
        .output();

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init_temp_repo() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("demo-repo");
        std::fs::create_dir_all(&repo).unwrap();

        let run = |args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .output()
                .expect("git command");
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };

        run(&["init", "-b", "main"]);
        run(&["config", "user.email", "test@local.dev"]);
        run(&["config", "user.name", "Local Tester"]);
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        run(&["add", "README.md"]);
        run(&["commit", "-m", "initial commit"]);

        (tmp, repo)
    }

    #[test]
    fn parses_porcelain_output_with_branches_detached_and_locked() {
        let raw = "\
worktree /tmp/repo
HEAD 1234567890abcdef1234567890abcdef12345678
branch refs/heads/main

worktree /tmp/repo-worktrees/feat-auth
HEAD fedcba0987654321fedcba0987654321fedcba09
branch refs/heads/feat/auth
locked reason here

worktree /tmp/repo-worktrees/detached-exp
HEAD aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
detached
prunable gitdir file points to non-existent location
";
        let list = parse_worktree_porcelain(raw);
        assert_eq!(list.len(), 3);
        assert!(list[0].is_main);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[0].short_sha(), "1234567");

        assert!(!list[1].is_main);
        assert_eq!(list[1].branch.as_deref(), Some("feat/auth"));
        assert!(list[1].is_locked);

        assert!(list[2].is_detached);
        assert!(list[2].is_prunable);
        assert_eq!(list[2].display_branch(), "detached");
    }

    #[test]
    fn sanitizes_branch_names_safely() {
        assert_eq!(sanitize_branch_dir_name("feat/acl-retry"), "feat-acl-retry");
        assert_eq!(
            sanitize_branch_dir_name("  ../evil//branch  "),
            "evil-branch"
        );
        assert_eq!(sanitize_branch_dir_name("..."), "agent-worktree");
    }

    #[test]
    fn create_list_dirty_guard_and_remove_worktree_end_to_end() {
        let (_tmp, repo) = init_temp_repo();

        let created = create_worktree(&repo, "feat/agent-1", None, None).expect("create worktree");
        assert_eq!(created.branch.as_deref(), Some("feat/agent-1"));
        assert!(!created.is_main);
        assert_eq!(created.dirty_files(), 0);

        // Modify a file inside the new worktree and verify dirty tracking + non-force protection.
        std::fs::write(created.path.join("README.md"), "hello\nworld\n").unwrap();
        std::fs::write(created.path.join("new.txt"), "untracked\n").unwrap();

        let all = list_worktrees(&repo).expect("list worktrees");
        assert_eq!(all.len(), 2);
        let wt = all.iter().find(|w| !w.is_main).unwrap();
        assert_eq!(wt.unstaged_files, 1);
        assert_eq!(wt.untracked_files, 1);
        assert_eq!(wt.diff_added, 1);

        // Refuses to remove main worktree
        assert!(remove_worktree(&repo, &repo, true).is_err());
        // Refuses to remove dirty worktree without force
        assert!(remove_worktree(&repo, &created.path, false).is_err());
        // Succeeds with force
        remove_worktree(&repo, &created.path, true).expect("force remove");
        assert_eq!(list_worktrees(&repo).unwrap().len(), 1);
    }
}
