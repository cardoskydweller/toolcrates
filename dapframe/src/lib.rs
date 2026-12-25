//! The framing of the Debug Adapter Protocol: header lines up to a blank line, then a body of exactly
//! `Content-Length` bytes. Every adapter writes `Content-Length`; dart and flutter also write `Content-Type`, so each
//! header line is parsed. The text of an error is safe to print: what the stream held is escaped in it.

use std::io::{self, BufRead, ErrorKind, Read, Write};
use toolcrates_escape::text_cut;

/// A larger body is refused before any memory is taken for it: no real message comes near this size.
pub const MAX_BODY: usize = 64 << 20;
const MAX_HEADER_LINE: usize = 8192;
const MAX_HEADERS: usize = 32;

/// The body of the next message. `Ok(None)` is an end of the stream between two messages. After an error the position
/// in the stream is not known, so stop reading.
pub fn read_frame<R: BufRead>(r: &mut R) -> Result<Option<Vec<u8>>, String> {
    let mut len: Option<usize> = None;
    let mut headers = 0;
    loop {
        let mut line = Vec::new();
        r.by_ref()
            .take(MAX_HEADER_LINE as u64 + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| format!("read failed: {e}"))?;
        if line.is_empty() && headers == 0 {
            return Ok(None);
        }
        if !line.ends_with(b"\n") {
            return Err(if line.len() > MAX_HEADER_LINE {
                format!("a header line longer than {MAX_HEADER_LINE} bytes")
            } else {
                "the stream ended inside a message header".into()
            });
        }
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            if headers == 0 {
                continue; // a blank line between two messages
            }
            break;
        }
        headers += 1;
        if headers > MAX_HEADERS {
            return Err(format!(
                "more than {MAX_HEADERS} header lines in one message"
            ));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("a header line with no colon: {}", text_cut(line, 80)))?;
        if name.trim().eq_ignore_ascii_case("content-length") {
            let value = value.trim();
            // `parse` also takes "+2"
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!(
                    "Content-Length is not a number: {}",
                    text_cut(value, 40)
                ));
            }
            let n = value
                .parse()
                .map_err(|_| format!("Content-Length is too large: {}", text_cut(value, 40)))?;
            if len.is_some_and(|old| old != n) {
                return Err("two different Content-Length headers in one message".into());
            }
            len = Some(n);
        }
    }
    let n = len.ok_or("a message with no Content-Length header")?;
    if n > MAX_BODY {
        return Err(format!(
            "Content-Length {n} is over the limit of {MAX_BODY} bytes"
        ));
    }
    let mut body = vec![0; n];
    r.read_exact(&mut body).map_err(|e| match e.kind() {
        ErrorKind::UnexpectedEof => {
            format!("the stream ended inside a message body (Content-Length {n})")
        }
        _ => format!("read failed: {e}"),
    })?;
    Ok(Some(body))
}

/// Writes one message with one call, then flushes. Two writers must share a lock.
pub fn write_frame<W: Write>(w: &mut W, body: &[u8]) -> io::Result<()> {
    let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    frame.extend_from_slice(body);
    w.write_all(&frame)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `dart debug_adapter` (Dart 3.14.4) wrote after one `initialize` request: two messages, each with a
    /// `Content-Type` line.
    const DART: &[u8] = include_bytes!("../tests/fixtures/dart-initialize.bin");
    /// From netcoredbg 3.2.0-1092 `--interpreter=vscode`: `Content-Length` only.
    const NETCOREDBG: &[u8] = b"Content-Length: 56\r\n\r\n{\"body\":{},\"event\":\"initialized\",\"seq\":3,\"type\":\"event\"}";

    fn all(mut raw: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        std::iter::from_fn(|| read_frame(&mut raw).transpose()).collect()
    }

    fn refused(raw: &[u8], why: &str) {
        let e = all(raw).unwrap_err();
        assert!(e.contains(why), "{e}");
    }

    #[test]
    fn reads_back_to_back_messages_of_two_adapters() {
        let bodies = all(&[NETCOREDBG, DART, NETCOREDBG].concat()).unwrap();
        assert_eq!(
            bodies.iter().map(Vec::len).collect::<Vec<_>>(),
            [56, 611, 56, 56]
        );
        assert!(
            bodies[1].starts_with(b"{\"seq\":1,\"type\":\"response\"")
                && bodies[1].ends_with(b"\"success\":true}")
        );
        assert_eq!(
            bodies[2],
            b"{\"seq\":2,\"type\":\"event\",\"body\":{},\"event\":\"initialized\"}"
        );
    }

    #[test]
    fn reads_a_message_that_arrives_in_pieces() {
        let mut one_byte_at_a_time = io::BufReader::with_capacity(1, DART);
        assert_eq!(
            read_frame(&mut one_byte_at_a_time).unwrap().unwrap().len(),
            611
        );
    }

    #[test]
    fn header_names_have_no_case_and_blank_lines_between_messages_are_skipped() {
        assert_eq!(
            all(b"\r\ncontent-length: 2\r\n\r\n{}\r\n\nCONTENT-LENGTH:0\n\n").unwrap(),
            [b"{}".to_vec(), vec![]]
        );
    }

    #[test]
    fn a_message_with_no_usable_length_is_refused() {
        refused(b"Content-Type: x\r\n\r\n{}", "no Content-Length");
        refused(b"{}\r\n\r\n", "no colon: {}");
        for bad in ["2x", "-2", "+2", ""] {
            refused(
                format!("Content-Length: {bad}\r\n\r\n{{}}").as_bytes(),
                "not a number",
            );
        }
        refused(
            b"Content-Length: 2\r\nContent-Length: 3\r\n\r\n{}",
            "two different",
        );
    }

    #[test]
    fn a_wrong_length_shows_as_a_bad_next_header() {
        // the next read starts inside the body: "}Content-Length" is a header of another name
        refused(
            b"Content-Length: 1\r\n\r\n{}Content-Length: 2\r\n\r\n{}",
            "no Content-Length",
        );
    }

    #[test]
    fn a_hostile_header_is_refused_at_its_limit() {
        refused(
            format!("Content-Length: {}\r\n\r\n", MAX_BODY + 1).as_bytes(),
            "over the limit",
        );
        refused(
            b"Content-Length: 999999999999999999999999\r\n\r\n",
            "too large",
        );
        let mut endless = &[b'a'; 20_000][..];
        assert!(
            read_frame(&mut endless)
                .unwrap_err()
                .contains("longer than")
        );
        assert_eq!(
            endless.len(),
            20_000 - MAX_HEADER_LINE - 1,
            "the rest was not read"
        );
        refused(
            "a: b\r\n".repeat(MAX_HEADERS + 1).as_bytes(),
            "more than 32 header lines",
        );
    }

    #[test]
    fn an_end_inside_a_message_is_an_error_and_between_messages_is_not() {
        assert_eq!(all(b"").unwrap().len(), 0);
        refused(b"Content-Length: 5", "inside a message header");
        refused(b"Content-Length: 5\r\n", "inside a message header");
        refused(b"Content-Length: 5\r\n\r\n{}", "inside a message body");
    }

    #[test]
    fn what_the_stream_held_is_escaped_in_an_error() {
        refused(b"\x1b]0;x\x07\r\n\r\n", "no colon: \\u{1b}]0;x\\u{7}");
        refused(
            "Content-Length: 2\u{202e}\r\n\r\n".as_bytes(),
            "not a number: 2\\u{202e}",
        );
    }

    #[test]
    fn a_message_is_written_with_one_call_and_reads_back() {
        struct Calls(Vec<Vec<u8>>);
        impl Write for Calls {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                self.0.push(b.to_vec());
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut w = Calls(vec![]);
        write_frame(&mut w, "{\"a\":\"é\"}".as_bytes()).unwrap();
        assert_eq!(w.0, ["Content-Length: 10\r\n\r\n{\"a\":\"é\"}".as_bytes()]);
        assert_eq!(all(&w.0[0]).unwrap(), ["{\"a\":\"é\"}".as_bytes()]);
    }
}
