//! The closed-pipe panic hook for the first line of a tool's `main`.
//!
//! Rust starts a program with SIGPIPE ignored, so `tool | head` makes the next `println!` panic with
//! "failed printing to stdout: Broken pipe". `install` keeps stderr empty for that one panic. The panic still
//! unwinds, so every `Drop` guard and cleanup runs. Never restore SIGPIPE's default instead: the process would
//! then end before its cleanups.

/// Wraps the current panic hook so that a panic whose text has "failed printing to stdout" prints nothing.
/// Every other panic goes to the previous hook as before.
pub fn install() {
    let h = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        if !i.to_string().contains("failed printing to stdout") {
            h(i)
        }
    }));
}
