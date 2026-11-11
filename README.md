# shared-crates

This repository holds the code that two or more command-line tools use. It is a Cargo workspace. Each component is
a small crate. A tool names only the crates that it uses. Do not copy a module from one tool into another tool. Add
the module here as a crate, and make the tools depend on it.

The crates use the Rust standard library only. Edition 2024.

| Crate | What it does |
|---|---|
| `since` | Reads a time bound from a command line and gives UTC epoch seconds. Formats epoch seconds back to text. |
| `clones` | Finds the git clones below a folder. Fetches them in parallel. |
| `quietpipe` | Installs the panic hook that keeps stderr empty when the reader of stdout closes the pipe. |

## How a tool depends on a crate

Add one line for each crate that the tool uses to the `[dependencies]` of the tool's `Cargo.toml`:

```toml
since = { git = "https://github.com/cardoskydweller/shared-crates", tag = "v0.1.0" }
clones = { git = "https://github.com/cardoskydweller/shared-crates", tag = "v0.1.0" }
quietpipe = { git = "https://github.com/cardoskydweller/shared-crates", tag = "v0.1.0" }
```

Cargo finds the crate by its name in the workspace. Use a tag, not a branch. A tag does not move, so a build of the
tool does not change when this repository changes.

## since

```rust
pub fn parse(s: &str, now_utc: i64, default_offset_secs: i32) -> Result<i64, String>
pub fn format(epoch: i64, offset_secs: i32) -> String      // "YYYY-MM-DD HH:MM"
pub fn format_iso_utc(epoch: i64) -> String                // "YYYY-MM-DDTHH:MM:SSZ"
pub fn now_utc() -> i64
```

`parse` accepts these forms:

- A duration back from now: `90s`, `30m`, `5h`, `3d`, `2w`. The number must have a unit.
- A date: `2026-11-11`. The result is midnight at the offset.
- A date and a time: `2026-11-11 09:30`, `2026-11-11T09:30`, `2026-11-11T09:30:15`.
- RFC 3339: `2026-11-11T07:30:00Z`, `2026-11-11T09:30:00.250+02:00`.

A date or a time can have an offset at its end: `Z`, `+02:00`, `+0200`, `-05:00`, or the word `SAST` (+02:00). A
space before the offset is permitted. Without an offset, `parse` uses `default_offset_secs`. For other text, `parse`
gives an error that names all the accepted forms.

`format_iso_utc` gives the form that `az --start-time` and the GitHub `>=` search filters accept.

Example:

```rust
let start = since::parse(&arg, since::now_utc(), 7200)?;
println!("changes since {}", since::format(start, 7200));
let filter = format!("created:>={}", since::format_iso_utc(start));
```

## clones

```rust
pub fn discover(root: &Path, max_depth: usize) -> Vec<PathBuf>
pub fn fetch_all(clones: &[PathBuf], jobs: usize) -> Vec<FetchResult>
pub fn fetch_all_with(clones: &[PathBuf], jobs: usize, on_done: impl Fn(&FetchResult) + Sync) -> Vec<FetchResult>
pub fn run_git(repo: &Path, args: &[&str], timeout: Duration) -> (i32, Vec<u8>, String)
pub struct FetchResult { pub path: PathBuf, pub ok: bool, pub message: Option<String> }
pub const FETCH_TIMEOUT: Duration   // 300 s
```

`discover` gives the clones at most `max_depth` folders below `root`, sorted. A clone is a folder that holds `.git`. A
`.git` folder and a `.git` file (a worktree) both count. `root` is depth 0, and its child folders are depth 1.
`discover` does not go into a clone. It does not go into a folder whose name starts with a dot. It follows symbolic
links to folders. It gives an empty list when it cannot read `root`.

`fetch_all` runs `git fetch --all --prune --quiet` in each clone. It runs `jobs` fetches at the same time. Each
worker takes the next clone from a shared atomic index. The results are in the order of `clones`. A fetch has no
credential prompt, and it stops after `FETCH_TIMEOUT`. When a fetch fails, `message` holds the `fatal:` and `error:`
lines of git, joined with "; ". When git writes no such line, `message` holds the last line of stderr. The crate
writes nothing to stdout or stderr. To show progress, use `fetch_all_with`: it calls `on_done` once for each clone,
from a worker thread, when that fetch ends.

`run_git` runs `git -C <repo> -c gc.auto=0 <args>` with the same settings as the fetch. It gives the exit code (124
on a timeout, 125 when git does not start), stdout and trimmed stderr.

Example:

```rust
let found = clones::discover(Path::new(&root), 1);
for r in clones::fetch_all(&found, 12).iter().filter(|r| !r.ok) {
    eprintln!("{}: {}", r.path.display(), r.message.as_deref().unwrap_or(""));
}
```

## quietpipe

```rust
pub fn install()
```

Rust starts a program with SIGPIPE ignored. Thus `tool | head` makes the next `println!` panic with "failed printing
to stdout: Broken pipe", and the panic text goes to stderr. `install` wraps the current panic hook. The new hook prints
nothing for a panic whose text has "failed printing to stdout". It sends all other panics to the previous hook. The
panic still unwinds, so each `Drop` guard and each cleanup runs.

Do not restore the default SIGPIPE action (`signal(13, …)`, `SIG_DFL`) instead. With the default action, the process
stops before its cleanups run.

Example (the first line of `main`):

```rust
fn main() {
    quietpipe::install();
    // ...
}
```

## Verified 2026-11-11

`cargo test --locked` on macOS (aarch64):

```
test tests::the_message_keeps_the_cause_not_the_last_advice_line ... ok
test discover_finds_clones_to_the_given_depth_and_not_inside_a_clone ... ok
test fetch_all_fetches_each_clone_and_keeps_each_failure_message ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.87s
test with_the_hook_a_closed_pipe_is_silent_and_cleanups_run ... ok
test without_the_hook_the_panic_shows ... ok
test other_panics_still_print ... ok
test tests::format_and_parse_round_trip_over_two_centuries ... ok
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

`cargo zigbuild --release --locked --target x86_64-unknown-linux-musl` (the Linux build that toolship runs):

```
    Finished `release` profile [optimized] target(s) in 0.56s
```

The tests check these points:

- `since`: the epochs of five dates are equal to the epochs that `TZ=UTC date -j -f … +%s` gives. Each date from
  1899-12-01 for 202 years goes through `format` and back through `parse` with no change. Leap years (2000, 2024
  yes; 1900, 2023, 2100 no) and month ends are correct. Each bad input gives the error with the accepted forms.
- `clones`: `discover` finds clones at depths 1, 2 and 3, and not inside a clone or a dot folder. `fetch_all` brings a
  new commit from a local bare remote into one clone. For a clone with a missing remote, `fetch_all` keeps the
  `fatal:` line. The tests make all repositories in their own temporary folder, with `GIT_CEILING_DIRECTORIES` set
  to that folder.
- `quietpipe`: the test binary runs itself again as a child that prints 100,000 lines into a pipe with no reader.
  With `install`, stderr is empty, the exit code is 101, and a `Drop` guard runs. Without `install` (the control),
  stderr has "failed printing to stdout". Another panic still prints.

## Extending

These items were not built on purpose:

- `since` does not read time zone names other than `SAST`. It does not read words such as `yesterday` or `today`.
  A bare number with no unit is an error, because `90` could mean seconds or a year. Add a form with a test in
  `bad_input_is_refused_with_the_accepted_forms` or `every_date_and_time_form_reads_the_same_instant`.
- `since` does not accept a leap second (`:60`).
- `clones` does not filter by name. The caller filters the list from `discover`. `dc-grep` filters by a substring
  of the folder name.
- `clones` does not print a progress line. The caller prints it from `on_done`.
- `clones` came from `dc-grep` (its `discover`, `run_git` and parallel fetch). Two changes: `discover` goes deeper
  than one level when `max_depth` is more than 1, and the failure message keeps the `fatal:` and `error:` lines. On
  2026-11-11, `dc-grep` kept only the last line of stderr. For a missing remote, that line was "and the repository
  exists.", which does not tell the cause.
- `dc-grep` and `dev` still have their own copies of this code. Moving them onto these crates is a separate task.
