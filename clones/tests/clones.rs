use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use toolcrates_clones as clones;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn scratch() -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("clones-test-{}-{n}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn git(scratch: &Path, cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Ex-Ample",
            "-c",
            "user.email=ex@example.invalid",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(cwd)
        .env("GIT_CEILING_DIRECTORIES", scratch)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn mark_clone(dir: &Path) {
    fs::create_dir_all(dir.join(".git")).unwrap();
}

#[test]
fn discover_finds_clones_to_the_given_depth_and_not_inside_a_clone() {
    let root = scratch();
    mark_clone(&root.join("a"));
    mark_clone(&root.join("a/inner"));
    mark_clone(&root.join("b/c"));
    mark_clone(&root.join("b/d/e"));
    mark_clone(&root.join(".hidden/f"));
    fs::create_dir_all(root.join("plain")).unwrap();
    fs::write(root.join("w"), "").unwrap();
    fs::create_dir_all(root.join("wt")).unwrap();
    fs::write(root.join("wt/.git"), "gitdir: elsewhere").unwrap();

    let rel = |v: Vec<PathBuf>| {
        v.into_iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(rel(clones::discover(&root, 1)), ["a", "wt"]);
    assert_eq!(rel(clones::discover(&root, 2)), ["a", "b/c", "wt"]);
    assert_eq!(rel(clones::discover(&root, 3)), ["a", "b/c", "b/d/e", "wt"]);
    assert_eq!(rel(clones::discover(&root, 0)), Vec::<String>::new());
    assert_eq!(clones::discover(&root.join("a"), 0), [root.join("a")]);
    assert!(clones::discover(&root.join("no-such-folder"), 3).is_empty());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn fetch_all_fetches_each_clone_and_keeps_each_failure_message() {
    let s = scratch();
    git(&s, &s, &["init", "-q", "--bare", "origin.git"]);
    git(&s, &s, &["clone", "-q", "origin.git", "seed"]);
    let seed = s.join("seed");
    git(&s, &seed, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&s, &seed, &["push", "-q", "origin", "main"]);
    let root = s.join("root");
    fs::create_dir(&root).unwrap();
    git(&s, &root, &["clone", "-q", "../origin.git", "good"]);
    git(&s, &root, &["init", "-q", "bad"]);
    git(
        &s,
        &root.join("bad"),
        &["remote", "add", "origin", "../../missing.git"],
    );
    git(&s, &seed, &["commit", "-q", "--allow-empty", "-m", "two"]);
    git(&s, &seed, &["push", "-q", "origin", "main"]);

    let found = clones::discover(&root, 1);
    assert_eq!(found, [root.join("bad"), root.join("good")]);
    let seen = Mutex::new(Vec::new());
    let results = clones::fetch_all_with(&found, 8, |r| seen.lock().unwrap().push(r.path.clone()));

    assert_eq!(
        results.iter().map(|r| &r.path).collect::<Vec<_>>(),
        [&root.join("bad"), &root.join("good")]
    );
    assert!(!results[0].ok);
    let msg = results[0].message.as_deref().unwrap();
    assert!(
        msg.starts_with("fatal: ") && msg.contains("missing.git"),
        "{msg}"
    );
    assert_eq!((results[1].ok, results[1].message.as_deref()), (true, None));
    let tip = git(&s, &seed, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(&s, &root.join("good"), &["rev-parse", "origin/main"]),
        tip,
        "the fetch brought commit two"
    );
    let mut seen = seen.into_inner().unwrap();
    seen.sort();
    assert_eq!(seen, found, "on_done ran once per clone");

    assert_eq!(
        clones::fetch_all(&found, 0),
        results,
        "zero jobs still runs one worker"
    );
    assert!(clones::fetch_all(&[], 4).is_empty());
    fs::remove_dir_all(&s).unwrap();
}
