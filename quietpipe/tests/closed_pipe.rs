//! Runs this test binary again as a child that prints into a pipe whose reader is gone (`harness = false`, so
//! no test runner writes to the child's stdout).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        std::fs::write(&self.0, "ran").unwrap();
    }
}

fn child(mode: &str, marker: PathBuf) {
    if mode != "nohook" {
        quietpipe::install();
    }
    let _cleanup = Cleanup(marker);
    if mode == "other" {
        panic!("Ex-Ample other panic");
    }
    for i in 0..100_000 {
        println!("line {i}");
    }
}

/// Exit code, stderr, and whether the child's cleanup ran.
fn run(mode: &str) -> (Option<i32>, String, bool) {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("quietpipe-test-{}-{n}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let marker = dir.join("cleanup");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = Command::new(std::env::current_exe().unwrap())
        .env("QUIETPIPE_CHILD", mode)
        .env("QUIETPIPE_MARKER", &marker)
        .stdout(writer)
        .output()
        .unwrap();
    let cleaned = marker.exists();
    std::fs::remove_dir_all(&dir).unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned(), cleaned)
}

fn main() {
    if let Ok(mode) = std::env::var("QUIETPIPE_CHILD") {
        return child(&mode, std::env::var_os("QUIETPIPE_MARKER").unwrap().into());
    }

    let (code, err, cleaned) = run("hook");
    assert_eq!(err, "", "with the hook, a closed pipe must leave stderr empty");
    assert!(cleaned, "the panic unwinds, so the cleanup runs");
    assert_eq!(code, Some(101));
    println!("test with_the_hook_a_closed_pipe_is_silent_and_cleanups_run ... ok");

    let (_, err, _) = run("nohook");
    assert!(err.contains("failed printing to stdout"), "control: without the hook the panic shows: {err}");
    println!("test without_the_hook_the_panic_shows ... ok");

    let (_, err, _) = run("other");
    assert!(err.contains("Ex-Ample other panic"), "other panics still print: {err}");
    println!("test other_panics_still_print ... ok");
}
