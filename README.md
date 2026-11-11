# toolcrates

This repository holds the code that two or more command-line tools use. It is a Cargo workspace. Each component is
a small crate. A tool names only the crates that it uses. Do not copy a module from one tool into another tool. Add
the module here as a crate, and make the tools depend on it.

This repository is public, so the CI of a tool can fetch it with no token. Do not put client code or client names in
it.

The crates use the Rust standard library only. Edition 2024.

| Crate (package) | Library name | Folder | What it does |
|---|---|---|---|
| `toolcrates-since` | `toolcrates_since` | `since/` | Reads a time bound from a command line and gives UTC epoch seconds. Formats epoch seconds back to text. |
| `toolcrates-clones` | `toolcrates_clones` | `clones/` | Finds the git clones below a folder. Fetches them in parallel. |

## How a tool depends on a crate

Add one line for each crate that the tool uses to the `[dependencies]` of the tool's `Cargo.toml`:

```toml
toolcrates-since = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.1.0" }
toolcrates-clones = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.1.0" }
```

Cargo finds the crate by its package name in the workspace. In Rust code, use the library name
(`toolcrates_since::parse`), or rename it once with `use toolcrates_since as since;`. Use a tag, not a branch. A tag
does not move, so a build of the tool does not change when this repository changes.

## toolcrates-since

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
use toolcrates_since as since;

let start = since::parse(&arg, since::now_utc(), 7200)?;
println!("changes since {}", since::format(start, 7200));
let filter = format!("created:>={}", since::format_iso_utc(start));
```

## toolcrates-clones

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
use toolcrates_clones as clones;

let found = clones::discover(Path::new(&root), 1);
for r in clones::fetch_all(&found, 12).iter().filter(|r| !r.ok) {
    eprintln!("{}: {}", r.path.display(), r.message.as_deref().unwrap_or(""));
}
```

## Verified 2026-11-11

`cargo test --locked` on macOS (aarch64):

```text
test tests::the_message_keeps_the_cause_not_the_last_advice_line ... ok
test discover_finds_clones_to_the_given_depth_and_not_inside_a_clone ... ok
test fetch_all_fetches_each_clone_and_keeps_each_failure_message ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.71s
test tests::leap_years_and_month_ends ... ok
test tests::format_and_parse_round_trip_over_two_centuries ... ok
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

`cargo zigbuild --release --locked --target x86_64-unknown-linux-musl` (the Linux build that toolship runs):

```text
    Finished `release` profile [optimized] target(s) in 0.51s
```

The tests check these points:

- `toolcrates-since`: the epochs of five dates are equal to the epochs that `TZ=UTC date -j -f … +%s` gives. Each
  date from 1899-12-01 for 202 years goes through `format` and back through `parse` with no change. Leap years (2000,
  2024 yes; 1900, 2023, 2100 no) and month ends are correct. Each bad input gives the error with the accepted forms.
- `toolcrates-clones`: `discover` finds clones at depths 1, 2 and 3, and not inside a clone or a dot folder.
  `fetch_all` brings a new commit from a local bare remote into one clone. For a clone with a missing remote,
  `fetch_all` keeps the `fatal:` line. The tests make all repositories in their own temporary folder, with
  `GIT_CEILING_DIRECTORIES` set to that folder.

## Extending

To add a crate:

1. Make a folder with the short name (for example `sha256/`).
2. Name the package `toolcrates-<name>` in its `Cargo.toml`. Use `version.workspace = true` and
   `edition.workspace = true`.
3. Add the folder to `members` in the root `Cargo.toml`.
4. Add a row to the table above, a section with the API and an example, and the test lines under **Verified**.
5. Run `toolship scan` on each changed file before the push. Then push a new tag. Do not move an old tag.

More crates are planned: `toolcrates-sha256`, `toolcrates-pidproof` and `toolcrates-ocr`.

The closed-pipe panic hook is not a crate here. Each tool keeps its own copy, and toolship checks it.

These items were not built on purpose:

- `toolcrates-since` does not read time zone names other than `SAST`. It does not read words such as `yesterday`
  or `today`. A bare number with no unit is an error, because `90` could mean seconds or a year. To add a form, add
  a test in `bad_input_is_refused_with_the_accepted_forms` or `every_date_and_time_form_reads_the_same_instant`.
- `toolcrates-since` does not accept a leap second (`:60`).
- `toolcrates-clones` does not filter by name. The caller filters the list from `discover`.
- `toolcrates-clones` does not print a progress line. The caller prints it from `on_done`.
- `toolcrates-clones` came from the clone search of an earlier private tool. Two things are different: `discover`
  goes deeper than one level when `max_depth` is more than 1, and the failure message keeps the `fatal:` and `error:`
  lines. The earlier tool kept only the last line of stderr. For a missing remote, that line was "and the repository
  exists.", which does not give the cause.
- The tools that have their own copies of this code still use them. Moving each tool onto these crates is a
  separate task.
