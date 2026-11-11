//! Find the git clones under a folder and fetch them in parallel.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// The longest one `git fetch` may run before it is killed.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(300);

/// The outcome of one clone's fetch. `message` is set only when `ok` is false.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResult {
    pub path: PathBuf,
    pub ok: bool,
    pub message: Option<String>,
}

/// Every git clone at most `max_depth` folders below `root`, sorted. A clone is a folder that holds `.git`
/// (a folder, or the file a worktree has). `root` itself is depth 0. The search does not go into a clone
/// or into a folder whose name starts with a dot. A `root` that cannot be read gives an empty list.
pub fn discover(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(root, max_depth, &mut found);
    found.sort();
    found
}

fn walk(dir: &Path, depth_left: usize, found: &mut Vec<PathBuf>) {
    if dir.join(".git").exists() {
        found.push(dir.to_path_buf());
    } else if depth_left > 0 {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if !entry.file_name().to_string_lossy().starts_with('.') && path.is_dir() {
                walk(&path, depth_left - 1, found);
            }
        }
    }
}

/// Runs `git fetch --all --prune --quiet` in each clone, `jobs` at a time, and returns one result per clone
/// in the order given.
pub fn fetch_all(clones: &[PathBuf], jobs: usize) -> Vec<FetchResult> {
    fetch_all_with(clones, jobs, |_| {})
}

/// `fetch_all`, calling `on_done` from a worker thread as each fetch ends (for a progress line on stderr).
pub fn fetch_all_with(
    clones: &[PathBuf],
    jobs: usize,
    on_done: impl Fn(&FetchResult) + Sync,
) -> Vec<FetchResult> {
    let next = AtomicUsize::new(0);
    let workers = jobs.max(1).min(clones.len().max(1));
    let mut done: Vec<(usize, FetchResult)> = thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some(path) = clones.get(i) else {
                            break mine;
                        };
                        let result = fetch(path);
                        on_done(&result);
                        mine.push((i, result));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a fetch worker panicked"))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

fn fetch(path: &Path) -> FetchResult {
    let (rc, _, err) = run_git(
        path,
        &["fetch", "--all", "--prune", "--quiet"],
        FETCH_TIMEOUT,
    );
    let message = (rc != 0).then(|| failure_message(rc, &err));
    FetchResult {
        path: path.to_path_buf(),
        ok: rc == 0,
        message,
    }
}

/// git's `fatal:` and `error:` lines joined with "; ". Without them, the last line of stderr.
fn failure_message(rc: i32, err: &str) -> String {
    let causes: Vec<&str> = err
        .lines()
        .filter(|l| l.starts_with("fatal:") || l.starts_with("error:"))
        .collect();
    if !causes.is_empty() {
        causes.join("; ")
    } else {
        err.lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map_or_else(|| format!("git fetch exited {rc}"), str::to_string)
    }
}

/// Runs `git -C repo -c gc.auto=0 <args>` with no prompt for credentials and no optional locks.
/// Returns the exit code (124 on a timeout, 125 when git cannot start), stdout, and trimmed stderr.
pub fn run_git(repo: &Path, args: &[&str], timeout: Duration) -> (i32, Vec<u8>, String) {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(repo)
        .arg("-c")
        .arg("gc.auto=0")
        .args(args);
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "/usr/bin/true")
        .env("GIT_OPTIONAL_LOCKS", "0");
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (125, Vec::new(), e.to_string()),
    };
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let out = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let err = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(25)),
            Err(_) => break None,
        }
    };
    let out = out.join().unwrap_or_default();
    let err = String::from_utf8_lossy(&err.join().unwrap_or_default())
        .trim()
        .to_string();
    match status {
        Some(s) => (s.code().unwrap_or(-1), out, err),
        None => (124, out, format!("timed out after {}s", timeout.as_secs())),
    }
}

#[cfg(test)]
mod tests {
    use super::failure_message;

    #[test]
    fn the_message_keeps_the_cause_not_the_last_advice_line() {
        // Captured from `git fetch --all --prune --quiet` against a missing remote and a missing GitHub repo.
        let err = "fatal: 'x/missing.git' does not appear to be a git repository\n\
                   fatal: Could not read from remote repository.\n\n\
                   Please make sure you have the correct access rights\nand the repository exists.\n\
                   error: could not fetch origin";
        assert_eq!(
            failure_message(128, err),
            "fatal: 'x/missing.git' does not appear to be a git repository; \
             fatal: Could not read from remote repository.; error: could not fetch origin"
        );
        assert_eq!(
            failure_message(1, "warning: odd\nsomething else\n"),
            "something else"
        );
        assert_eq!(failure_message(1, ""), "git fetch exited 1");
        assert_eq!(
            failure_message(124, "timed out after 300s"),
            "timed out after 300s"
        );
    }
}
