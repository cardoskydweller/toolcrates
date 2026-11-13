# toolcrates

This repository holds the code that two or more command-line tools use. It is a Cargo workspace. Each component is
a small crate. A tool names only the crates that it uses. Do not copy a module from one tool into another tool. Add
the module here as a crate, and make the tools depend on it.

This repository is public, so the CI of a tool can fetch it with no token. Do not put client code or client names in
it.

Edition 2024. `toolcrates-since`, `toolcrates-clones` and `toolcrates-sha256` use the Rust standard library only.
`toolcrates-pidproof` uses `libc` on macOS. `toolcrates-ocr` and `toolcrates-copilot` use `serde_json`.
`toolcrates-ocr` also uses the `objc2` crates on macOS. The section "Dependencies" gives each cost.

| Crate (package) | Library name | Folder | What it does |
|---|---|---|---|
| `toolcrates-since` | `toolcrates_since` | `since/` | Reads a time bound from a command line and gives UTC epoch seconds. Formats epoch seconds back to text. |
| `toolcrates-clones` | `toolcrates_clones` | `clones/` | Finds the git clones below a folder. Fetches them in parallel. |
| `toolcrates-sha256` | `toolcrates_sha256` | `sha256/` | Gives the SHA-256 of bytes as hex. |
| `toolcrates-pidproof` | `toolcrates_pidproof` | `pidproof/` | Reads facts about a pid from the macOS kernel. Proves that a recorded pid is still the same process. |
| `toolcrates-ocr` | `toolcrates_ocr` | `ocr/` | Reads the text on a PNG screenshot with Apple Vision. |
| `toolcrates-copilot` | `toolcrates_copilot` | `copilot/` | Reads the events and the usage file of a `copilot -p` run: the review, the tools, the session, the credits and the stop reason. |

## How a tool depends on a crate

Add one line for each crate that the tool uses to the `[dependencies]` of the tool's `Cargo.toml`:

```toml
toolcrates-since = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.3.0" }
toolcrates-clones = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.3.0" }
toolcrates-sha256 = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.3.0" }
toolcrates-pidproof = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.3.0" }
toolcrates-ocr = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.3.0" }
toolcrates-copilot = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.3.0" }
```

Tag `v0.1.0` has only `toolcrates-since` and `toolcrates-clones`. Tag `v0.2.0` adds `toolcrates-sha256`,
`toolcrates-pidproof` and `toolcrates-ocr`. Tag `v0.3.0` adds `toolcrates-copilot`. The code of the older crates is
the same in each tag.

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

## toolcrates-sha256

```rust
pub fn hex(data: &[u8]) -> String   // 64 lowercase hex digits
```

`hex` gives the SHA-256 (FIPS 180-4) of `data`. It has no dependencies. The code came from `src/sha256.rs` of the
tool ledger (commit b8aa70b). The tool seatrun has the same code (commit 14db7ba).

Example:

```rust
let sum = toolcrates_sha256::hex(&std::fs::read(&path)?);
println!("{sum}  {}", path.display());
```

## toolcrates-pidproof

```rust
pub enum Proof { Same, Gone, Reused { now_started: u64 } }
pub fn parse_lstart(s: &str) -> Option<u64>            // "Mon Oct 12 12:48:00 2026" (UTC) to epoch seconds
pub fn lstart_utc(secs: u64) -> String                  // epoch seconds to the text that `ps -o lstart=` gives
// macOS only:
pub fn start_secs(pid: i32) -> Option<u64>
pub fn prove(pid: i32, recorded: u64) -> Proof
pub fn parent(pid: i32) -> Option<i32>
pub fn cwd(pid: i32) -> Option<String>
pub fn children(pid: i32) -> Vec<i32>
pub fn args(pid: i32) -> Option<Vec<String>>
pub fn stdout_path(pid: i32) -> Option<PathBuf>
```

A pid can go to a new process after the old process stops. To prove that a pid is the same process, record the pid
and its start time. Later, `prove` reads the start time from the kernel again:

- `Same`: the process is alive, and its start time is equal to the recorded time.
- `Gone`: no process has the pid.
- `Reused`: a different process has the pid. `now_started` is its start time.

`parse_lstart` and `lstart_utc` read and write the start time as `LC_ALL=C TZ=UTC ps -o lstart=` gives it. Claude
Code's process registry (`~/.claude/sessions/<pid>.json`) records `procStart` in this format.

The kernel functions use libproc (`proc_pidinfo`, `proc_listchildpids`, `proc_pidfdinfo`) and `sysctl`
(`KERN_PROCARGS2`). They exist only on macOS. On other targets the crate has only `Proof`, `parse_lstart` and
`lstart_utc`, so a call to a kernel function does not compile there. The crate does not give a false answer on
Linux.

`cwd` gives the current folder. `children` gives the processes whose parent is `pid`. `args` gives the arguments of
the process as it got them. `stdout_path` gives the file that the standard output of the process writes to, and
`None` for a pipe or a terminal.

The code came from `src/proc.rs` of the tool fleet (commit 81ff895) and `src/proc.rs` of the tool machina (commit
da9a91b). machina had copied `start_secs`, `parse_lstart`, `prove` and their tests from fleet. The crate has the
functions and the tests of the two files.

Example:

```rust
use toolcrates_pidproof::{Proof, prove, start_secs};

let start = start_secs(pid).ok_or("no such process")?;
// ... later ...
if prove(pid, start) != Proof::Same {
    println!("process {pid} stopped");
}
```

## toolcrates-ocr

```rust
pub struct Text { pub s: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64 }   // cx(), cy()
pub enum Level { Fast, Accurate }
pub const DEFAULT_LEVEL: Level = Level::Fast;
pub fn recognize(png: &Path, level: Level) -> Result<Vec<Text>, String>
pub fn to_json(texts: &[Text]) -> String
pub fn parse_json(s: &str) -> Result<Vec<Text>, String>
```

`recognize` reads the text on a PNG with the text recognizer of Apple Vision. It gives one `Text` for each line of
text, from top to bottom, then from left to right. The box of each `Text` is a fraction of the image, with the origin
at the top left. Vision has its origin at the bottom left, and `recognize` changes it.

To tap a `Text`, multiply `cx()` and `cy()` by the screen size in points. The scale factor of the screenshot is not
necessary.

- Use `Level::Fast`. `Level::Accurate` compiles a detector on the first read by each new build of a binary. That
  read took 61 s to 72 s on 2026-10-12. `Fast` read the test screen in 3.7 s on the first read, and in 0.5 s after.
- `recognize` turns off language correction. Language correction changes an email address into words.
- When the PNG does not exist, `recognize` gives the error "no screenshot at <path>", not an empty list.
- On a target that is not macOS, `recognize` gives the error "reading the screen needs macOS (Apple Vision)". The
  crate still compiles there.

`to_json` and `parse_json` write and read a list of `Text` as JSON, for test fixtures.

The crate calls Vision through the `objc2` bindings, which link the system frameworks. It has no build script and no
helper process. The code came from `src/ocr.rs` of the tool simsignin (commit 32259ec). The tool dev had a copy for
`Level::Fast` only (`src/ocr.rs`, commit 7f295ff).

The test image `ocr/tests/fixtures/ocr-synthetic.png` holds only the text "example-login.test", "Welcome back", "Email
address" and "Sign in". `ocr/tests/fixtures/ocr-synthetic.swift` draws it: `swift ocr-synthetic.swift <out.png>`.

Example:

```rust
use toolcrates_ocr::{Level, recognize};

let texts = recognize(Path::new("screen.png"), Level::Fast)?;
let sign_in = texts.iter().find(|t| t.s == "Sign in").ok_or("no Sign in")?;
let (x, y) = (sign_in.cx() * width_pt, sign_in.cy() * height_pt);
```

## toolcrates-copilot

```rust
pub struct Events {
    pub review: Option<String>, pub disabled: Option<String>, pub tools: BTreeMap<String, usize>,
    pub sandbox_true: usize, pub sandbox_false: usize,
    pub session_id: Option<String>, pub cap: Option<u64>, pub limits_final: bool,
    pub exit_code: Option<i64>, pub credits: Option<f64>,
}
pub enum Stop { Done, Cap, Error, Killed }          // as_str(): "done", "cap", "error", "killed"
pub fn events(text: &str) -> Events                 // stdout of `copilot -p --output-format json`
impl Events { pub fn stop(&self, used: Option<f64>) -> Stop }
pub fn usage_credits(usage_json: &str) -> Option<f64>   // the file of --usage-output-file
pub fn json_lines(text: &str) -> impl Iterator<Item = serde_json::Value> + '_
```

`events` reads the lines of stdout that are JSON. It skips any other line. It gives:

- `review`: the last `assistant.message` that has text and no tool request. A message with tool requests says what
  the seat reads next, so it is not the review.
- `disabled`: the `Disabled tools: …` line. `tools`: each tool that ran, with its count. `sandbox_true` and
  `sandbox_false`: how many tool results say `sandboxApplied` true and false. Copilot writes it as a string or as a
  boolean, and `events` reads both.
- `session_id` and `cap` from `session.start` (`sessionLimits.maxAiCredits`). When the run has no `session.start`,
  `session_id` comes from the `result` event.
- `limits_final`: the last `Session limits:` message says that the next model call is final.
- `exit_code`: the `exitCode` of the `result` event. It is `None` when the run has no `result` event.
- `credits`: the AI credits at the last `session.usage_checkpoint`.

`stop` gives the reason that the run ended. It checks in the order that `gopola weight` uses:

1. No `result` event: `Killed`.
2. `limits_final` is true, or the credits used are at or over the cap: `Cap`.
3. The exit code is not 0: `Error`.
4. Else `Done`.

`used` is the credits from the usage file. When it is `None`, `stop` uses `credits`.

`usage_credits` gives `totalNanoAiu` of the usage file divided by 10⁹. The help of the CLI does not define the unit,
so this number is an estimate. A seat that stops at its cap exits with code 0, so only `stop` shows that it stopped
there.

The code came from `src/parse.rs` of the tool seatrun (`copilot_events` and `json_lines`, commit cdccd29). The
fields from `session_id` on are new: the tool copseat needs them.

Example:

```rust
use toolcrates_copilot::{Stop, events, usage_credits};

let ev = events(&std::fs::read_to_string("out.jsonl")?);
let used = usage_credits(&std::fs::read_to_string("usage.json")?);
if ev.stop(used) == Stop::Cap {
    println!("session {:?} stopped at its cap", ev.session_id);
}
```

The fixtures hold real runs, with the session id replaced and the paths removed. `copilot-events.jsonl` is a
read-only review seat (from seatrun). `write-seat-cap.jsonl` is a write seat that stopped at a cap of 100 credits.
`write-seat-done.jsonl` is a write seat that ended at 17.4 of 60 credits.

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

### The crates of v0.2.0

`cargo test --workspace --locked` on macOS (aarch64). The tests of since and clones also ran, with the same result
as above:

```text
test tests::a_missing_screenshot_is_an_error_not_an_empty_screen ... ok
test tests::json_round_trips ... ok
test tests::vision_reads_the_synthetic_screen_with_a_top_left_origin ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s
test kernel::tests::a_pid_with_no_process_is_gone ... ok
test tests::lstart_reads_and_writes_the_registrys_format ... ok
test kernel::tests::our_parent_and_cwd_are_readable ... ok
test kernel::tests::our_own_start_matches_what_ps_prints ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test tests::the_standards_vectors ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

`cargo zigbuild --release --locked --workspace --target x86_64-unknown-linux-musl`:

```text
    Finished `release` profile [optimized] target(s) in 3.56s
```

A separate crate depended on the three crates by `path`, called one function of each, and ran:

```text
sha256(abc) = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
pid 58960 started Wed Nov 11 11:31:10 2026: Same
ocr: ["example-login.test", "Welcome back", "Email address", "Sign in"]
```

The tests check these points:

- `toolcrates-sha256`: four hashes are equal to the vectors of the standard. The inputs are the empty input, `abc`,
  a 56-byte input and one million `a`. For the 56-byte input, the pad goes into a second block.
- `toolcrates-pidproof`: two real registry entries read to the correct epoch, and back to the same text. A day with
  one digit reads with one or two spaces. Five bad inputs give `None`. The start time of the test process from the
  kernel is equal to the start time that `ps` gives. `prove` gives `Same` for that time and `Reused` for one second
  before it. Pid 0, -1 and a pid above the macOS maximum give `None` or `Gone`. `parent` is equal to `getppid()`,
  and `cwd` is the current folder.
- `toolcrates-ocr`: Vision reads the test image. "Email address" and "Sign in" are at most 8 points from where the
  Swift script drew them. "Sign in" is in the horizontal center, and the list ends with "Sign in". A missing file is
  an error. JSON goes through `to_json` and `parse_json` with no change.

### The crate of v0.3.0 (verified 2026-11-13)

`cargo test --workspace --locked` on macOS (aarch64). The tests of the older crates also ran, with the same result as
above:

```text
test tests::the_credits_of_the_usage_file_decide_when_they_reach_the_cap ... ok
test tests::a_run_that_finished_under_its_cap_is_done ... ok
test tests::a_run_with_no_result_event_was_killed_and_a_failed_exit_is_an_error ... ok
test tests::a_run_stopped_at_its_cap_gives_the_session_the_cap_the_credits_and_stop_cap ... ok
test tests::the_usage_file_gives_credits_as_nano_aiu_over_a_billion ... ok
test tests::events_give_the_review_the_disabled_tools_the_tools_and_the_sandbox ... ok
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

`cargo zigbuild --release --locked --workspace --target x86_64-unknown-linux-musl`:

```text
    Finished `release` profile [optimized] target(s) in 3.10s
```

The tests check these points:

- `toolcrates-copilot`: a real review seat gives the same review, disabled tools, tool counts and sandbox counts as
  before the code moved from seatrun. A write seat that stopped at a cap of 100 credits gives its
  session, the cap, 98.90212 credits and the stop reason `Cap`. A write seat that ended at 17.4 of 60 credits is
  `Done`. When the usage file shows the cap, and the events have no "next model call is final" line, the reason is
  `Cap`. A run with no `result` event is `Killed`, and a failed exit code is `Error`. The usage file gives
  `totalNanoAiu` divided by 10⁹, and bad JSON gives `None`.

## Extending

To add a crate:

1. Make a folder with the short name of the crate (for example `<name>/`).
2. Name the package `toolcrates-<name>` in its `Cargo.toml`. Use `version.workspace = true` and
   `edition.workspace = true`.
3. Add the folder to `members` in the root `Cargo.toml`.
4. Add a row to the table above, a section with the API and an example, and the test lines under **Verified**.
5. Run `toolship scan` on each changed file before the push. Then push a new tag. Do not move an old tag.

Add a crate when a second tool needs the code. Do not add client code or client names. Code for one client goes in
a private repository.

The closed-pipe panic hook is not a crate here. It is about three lines. Each tool keeps its own copy, and toolship
checks it before a ship (owner ruling, 2026-11-11).

### Dependencies

`cargo tree -p <crate> -e normal` on 2026-11-11:

- `toolcrates-sha256`: none.
- `toolcrates-pidproof`: `libc` 0.2.191, on macOS only. On Linux: none.
- `toolcrates-ocr`: `serde_json` 1.0.154 (with `itoa`, `memchr`, `serde_core`, `zmij`). On macOS also `objc2`,
  `objc2-encode`, `objc2-core-foundation`, `objc2-foundation`, `objc2-vision` and `bitflags`. These are the same
  crates that simsignin and dev use.
- `toolcrates-copilot`: `serde_json` 1.0.154 (with `itoa`, `memchr`, `serde_core`, `zmij`). Nothing else.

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
- `toolcrates-pidproof` has no kernel functions for Linux. The tools that use them build for macOS only. A function
  that gives `None` on Linux would make `prove` say `Gone` for a live process.
- `toolcrates-ocr` has no recognizer for Linux. `recognize` gives an error there.
- `toolcrates-ocr` does not keep the copy of dev. That copy had `Level::Fast` only, no check for a missing file, and
  a `parse_json` that stopped the program on bad JSON. dev calls `recognize` with `Level::Fast` and reads the
  `Result`.
- `toolcrates-copilot` does not read the session files that Copilot keeps on disk. `gopola weight` reads those. The
  crate reads only what `copilot -p` writes to stdout and to its usage file.
- `toolcrates-copilot` does not read the stdout of a sealed review seat further than `review`, `disabled`, `tools` and
  the sandbox counts. The proof of that seat stays in seatrun.
- The tools that have their own copies of this code still use them. Moving each tool onto these crates is a
  separate task.
