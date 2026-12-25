# toolcrates

This repository holds the code that two or more command-line tools use. It is a Cargo workspace. Each component is
a small crate. A tool names only the crates that it uses. Do not copy a module from one tool into another tool. Add
the module here as a crate, and make the tools depend on it.

This repository is public, so the CI of a tool can fetch it with no token. Do not put client code or client names in
it.

Edition 2024. `toolcrates-since`, `toolcrates-clones`, `toolcrates-sha256` and `toolcrates-escape` use the Rust
standard library only. `toolcrates-pidproof` uses `libc` on macOS. `toolcrates-ocr` and `toolcrates-copilot` use
`serde_json`. `toolcrates-ocr` also uses the `objc2` crates on macOS.

`toolcrates-dapframe` uses `toolcrates-escape`. The section "Dependencies" gives each cost.

| Crate (package) | Library name | Folder | What it does |
|---|---|---|---|
| `toolcrates-since` | `toolcrates_since` | `since/` | Reads a time bound from a command line and gives UTC epoch seconds. Formats epoch seconds back to text. |
| `toolcrates-clones` | `toolcrates_clones` | `clones/` | Finds the git clones below a folder. Fetches them in parallel. |
| `toolcrates-sha256` | `toolcrates_sha256` | `sha256/` | Gives the SHA-256 of bytes as hex. |
| `toolcrates-pidproof` | `toolcrates_pidproof` | `pidproof/` | Reads facts about a pid from the macOS kernel. Proves that a recorded pid is still the same process. |
| `toolcrates-ocr` | `toolcrates_ocr` | `ocr/` | Reads the text on a PNG screenshot with Apple Vision. |
| `toolcrates-copilot` | `toolcrates_copilot` | `copilot/` | Reads the events and the usage file of a `copilot -p` run: the review, the tools, the session, the credits and the stop reason. |
| `toolcrates-escape` | `toolcrates_escape` | `escape/` | Writes the characters that drive a terminal or hide text as visible escapes, in text and in JSON. |
| `toolcrates-dapframe` | `toolcrates_dapframe` | `dapframe/` | Reads and writes the `Content-Length` messages of the Debug Adapter Protocol (DAP). |

## How a tool depends on a crate

Add one line for each crate that the tool uses to the `[dependencies]` of the tool's `Cargo.toml`:

```toml
toolcrates-since = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
toolcrates-clones = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
toolcrates-sha256 = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
toolcrates-pidproof = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
toolcrates-ocr = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
toolcrates-copilot = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
toolcrates-escape = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
toolcrates-dapframe = { git = "https://github.com/cardoskydweller/toolcrates", tag = "v0.4.0" }
```

Tag `v0.1.0` has only `toolcrates-since` and `toolcrates-clones`. Tag `v0.2.0` adds `toolcrates-sha256`,
`toolcrates-pidproof` and `toolcrates-ocr`. Tag `v0.3.0` adds `toolcrates-copilot`. Tag `v0.4.0` adds
`toolcrates-escape` and `toolcrates-dapframe`. The code of the older crates is the same in each tag.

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

## toolcrates-escape

```rust
pub fn text(s: &str) -> String                    // one line: \n, \t, \u{1b}, \u{202e}
pub fn lines(s: &str) -> String                   // the same, but newlines and tabs stay
pub fn text_cut(s: &str, max: usize) -> String    // text, cut to max characters: "abcd…(+2 chars)"
pub fn json(json_text: &str) -> String            // JSON text with \uXXXX escapes
```

Text that a tool did not write can hold an escape sequence. Such a sequence can move the cursor, clear the screen or
set the window title. Other characters change the order of a line or hide a part of it. Send each such text through
one of these functions before you print it.

These characters always become escapes:

- The control characters: C0 (with ESC, newline and tab), DEL and C1.
- The bidi controls, the zero-width space, the byte order mark and the tag characters. These are in the Unicode
  property `Default_Ignorable_Code_Point`, and the crate has all of that property except the five characters below.
- The line separator (U+2028), the paragraph separator (U+2029) and the annotation marks (U+FFF9 to U+FFFB).

Five invisible characters have a function in normal text: the joiners U+200C and U+200D, the emoji selectors U+FE0E
and U+FE0F, and the soft hyphen U+00AD. One of them alone stays, so a family emoji and a Persian word stay correct.
They become escapes in these conditions:

- The character comes directly after a different one of the five, after the same one, or after a selector U+FE00 to
  U+FE0D. A run of them can carry hidden data. U+200D after an emoji selector is an exception: it is a part of a real
  emoji.
- A joiner has nothing to join. It is at the start of the text, or it comes after an ASCII character, a blank or a
  character that became an escape.

`text` does not escape a backslash. Thus the text `\n` in a file and a real newline look the same in the output.

`json` takes the text that `serde_json` wrote, compact or pretty. `serde_json` escapes only the characters below
U+0020. The result decodes to the same value. Give it JSON text only: for other text, use `text` or `lines`.

Example:

```rust
use toolcrates_escape as escape;

println!("{}", escape::text(&session_name));
eprintln!("error: {}", escape::text_cut(&stderr, 200));
println!("{}", escape::json(&serde_json::to_string_pretty(&report)?));
```

The set and the rule for joiners came from `src/transcript.rs` of the tool gopola (commit ea5e0e6). `text_cut` came
from `src/out.rs` of the tool dapprobe (commit fc3da57). The other copies were in machina (`src/shown.rs`, commit
9ebd4f8), dartvm (now isolens, `src/out.rs`) and lumenctl (`src/table.rs`). The copies were not the same. The table gives each
difference and the choice of the crate:

| Difference | The copies | The crate |
|---|---|---|
| The set | machina, dapprobe and dartvm: control characters, U+200B to U+200F, U+202A to U+202E, U+2066 to U+2069, U+FEFF. lumenctl: also U+061C, U+2028, U+2029 and U+2060 to U+2064. gopola: `Default_Ignorable_Code_Point` and U+FFF9 to U+FFFB. | All of these. The small sets let tag characters through, and those can hold a hidden sentence. |
| One joiner in an emoji or a word | gopola: it stays. The others: always an escape. | It stays. The escape makes emoji and Persian text incorrect. |
| A joiner at the start of a text or after an escape | gopola: it stays. The others: an escape. | An escape. It joins nothing there, and a name with it looks the same as the name without it. |
| A newline, a tab, a carriage return | dapprobe and dartvm: `\n`, `\t`, `\r`. machina and gopola: `\u{a}`, `\u{9}`, `\u{d}`. | `\n`, `\t`, `\r`. A person reads these at once. |
| The replacement | lumenctl: U+FFFD for each character. The others: an escape. | An escape. It shows which character was there. |
| Characters above U+FFFF in JSON | gopola: a surrogate pair. dapprobe and dartvm: their sets have no such character. | A surrogate pair. JSON has no other escape for them. |
| Pretty JSON | No copy had it. machina and lumenctl print pretty JSON with no escape. | The newlines and tabs between the tokens stay. |

When a tool moves to the crate, its tests that expect `\u{a}`, U+FFFD or the smaller set need the new text. For one
input, machina, dapprobe, dartvm and lumenctl then show less: one joiner after a letter that is not ASCII stays.

## toolcrates-dapframe

```rust
pub fn read_frame<R: BufRead>(r: &mut R) -> Result<Option<Vec<u8>>, String>   // the body of the next message
pub fn write_frame<W: Write>(w: &mut W, body: &[u8]) -> io::Result<()>
pub const MAX_BODY: usize                                                     // 64 MiB
```

A DAP message has header lines, a blank line and a body. The header `Content-Length` gives the size of the body in
bytes. `dart debug_adapter` and the flutter adapter also send a `Content-Type` line. netcoredbg does not.

`read_frame` gives the bytes of the body. It does not parse the JSON. It gives `Ok(None)` when the stream ends between
two messages. It refuses these streams:

- The stream ends in a header or in a body.
- A header line has no colon, or is longer than 8192 bytes. A message has more than 32 header lines.
- `Content-Length` is not there, is not a number, or is there two times with different values.
- `Content-Length` is more than `MAX_BODY`. `read_frame` refuses it before it takes memory for the body.

After an error, stop. The reader does not know its position in the stream. The text of an error is safe to print: the
crate sends the text from the stream through `toolcrates_escape::text_cut`.

`write_frame` writes the header and the body with one call, then it flushes. When two threads write to the same
stream, use a lock.

Example:

```rust
use toolcrates_dapframe::{read_frame, write_frame};

write_frame(&mut adapter_stdin, br#"{"seq":1,"type":"request","command":"initialize"}"#)?;
while let Some(body) = read_frame(&mut adapter_stdout)? {
    let message: serde_json::Value = serde_json::from_slice(&body)?;
}
```

The code came from `src/frame.rs` of the tool dapprobe (commit fc3da57). The proxy of zed-flutter-reload had a
second reader (`proxy/src/main.rs`). The table gives each difference and the choice of the crate:

| Difference | dapprobe | zed-flutter-reload | The crate |
|---|---|---|---|
| The stream ends in a header | An error | The same as a normal end | An error. A cut message is not a normal end. |
| Limits on the body and the header | 64 MiB, 8192 bytes, 32 lines | None | The limits. A bad length must not take all the memory. |
| A `Content-Length` that is not a number | Refused | Ignored, or the last good value | Refused. |
| Two different lengths | Refused | The last one | Refused. Two readers can disagree on where the body ends. |
| A header line with no colon | Refused | Ignored | Refused. It shows that the stream is out of step. |
| The error type | `String` | `io::Error` | `String`, as in the other crates. For an `io::Error`, use `map_err(io::Error::other)`. |
| The write | One call | Three calls | One call. |

The fixture `dapframe/tests/fixtures/dart-initialize.bin` is the output of `dart debug_adapter` (Dart 3.14.4) after
one `initialize` request. It has two messages, and no path or name in them.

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

### The crates of v0.4.0

Verified 2026-12-25. `cargo test --workspace --locked` on macOS (aarch64). The tests of the older crates also ran, with
the same result as above:

```text
test tests::a_message_is_written_with_one_call_and_reads_back ... ok
test tests::an_end_inside_a_message_is_an_error_and_between_messages_is_not ... ok
test tests::a_wrong_length_shows_as_a_bad_next_header ... ok
test tests::header_names_have_no_case_and_blank_lines_between_messages_are_skipped ... ok
test tests::a_hostile_header_is_refused_at_its_limit ... ok
test tests::reads_a_message_that_arrives_in_pieces ... ok
test tests::reads_back_to_back_messages_of_two_adapters ... ok
test tests::a_message_with_no_usable_length_is_refused ... ok
test tests::what_the_stream_held_is_escaped_in_an_error ... ok
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test tests::a_joiner_with_nothing_to_join_is_written ... ok
test tests::lines_keeps_newlines_and_tabs_only ... ok
test tests::a_cut_counts_the_escaped_characters_that_it_removed ... ok
test tests::control_c1_bidi_and_zero_width_characters_become_visible_escapes ... ok
test tests::a_run_of_shaping_characters_is_written ... ok
test tests::characters_that_shape_emoji_and_words_stay ... ok
test tests::json_text_decodes_to_the_same_value_compact_and_pretty ... ok
test tests::the_hidden_set_is_the_one_that_unicode_gives ... ok
test tests::no_character_reaches_the_output_raw_in_any_function ... ok
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.62s
```

`cargo zigbuild --release --locked --workspace --target x86_64-unknown-linux-musl`:

```text
    Finished `release` profile [optimized] target(s) in 2.74s
```

A script compared the set of `toolcrates-escape` with `DerivedCoreProperties.txt` of Unicode 16.0.0 and 17.0.0. The
set of Unicode here is `Default_Ignorable_Code_Point` and the control characters. The two versions gave the same
differences:

```text
in Unicode only: 00AD 200C 200D FE0E FE0F
in the crate only: 2028 2029 FFF9 FFFA FFFB
```

A separate program used the two crates for a full session with `dart debug_adapter` (Dart 3.14.4): `initialize`,
`launch`, `configurationDone` and `disconnect`. The Dart program printed colours, a C1 control, a bidi override, a
zero-width space and an emoji with a joiner. The program read each message and compared the JSON before and after
`json`. The end of its output:

```text
 151 bytes  event    output
      text: plain \u{1b}[31mred\u{1b}[0m \u{9b}2J \u{202e}desrever\u{202c} a\u{200b}b 👩‍💻\n
      json: "plain \u001b[31mred\u001b[0m \u009b2J \u202edesrever\u202c a\u200bb 👩‍💻\n"
  56 bytes  event    terminated
  82 bytes  response disconnect
end: Ok(None); 17 messages, 2067 body bytes; adapter exit status: 0
```

Copies of five tools ran their own tests with the crates in place of their code:

- dapprobe (the two crates), dartvm and the proxy of zed-flutter-reload: all tests passed with no change (40, 39 and 7).
- machina: 2 of 115 tests failed. One expected `\u{a}` for a newline. One expected U+2065 and U+206A to stay.
- gopola: 3 of 474 tests failed. Two expected `\u{a}` and `\u{9}`. One expected a joiner alone to stay.

These are the differences in the table of `toolcrates-escape`. With the new text in those five tests, all tests of
machina and gopola passed. There was no such run for lumenctl: it changes from U+FFFD to escapes.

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
- `toolcrates-escape`: none (2026-12-25). Its tests use `serde_json`.
- `toolcrates-dapframe`: `toolcrates-escape` only (2026-12-25).

These items were not built on purpose:

- `toolcrates-escape` has no function that gives U+FFFD in place of an escape. An escape tells the reader more.
- `toolcrates-escape` has no option to escape each joiner. One rule for all tools is easier to test.
- `toolcrates-escape` does not find letters that look the same, such as a Cyrillic and a Latin "a". It also does not
  remove all hidden data. One selector or soft hyphen after a letter stays, and one joiner after a letter that is not
  ASCII stays.
- `toolcrates-escape` has no print macro. Each tool keeps its own.
- `toolcrates-dapframe` does not parse the JSON, count `seq` numbers or start an adapter. dapprobe does that.
- `toolcrates-dapframe` has no async reader. The tools that use it have threads.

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
