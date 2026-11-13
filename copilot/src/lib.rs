//! Readers for what `copilot -p --output-format json` leaves on stdout, and for its `--usage-output-file`.

use serde_json::Value;
use std::collections::BTreeMap;

/// What one `copilot -p --output-format json` run left on stdout.
#[derive(Debug, Default, PartialEq)]
pub struct Events {
    /// The last message with text and no tool request.
    pub review: Option<String>,
    /// The `Disabled tools: …` line.
    pub disabled: Option<String>,
    /// Each tool that ran, with its count.
    pub tools: BTreeMap<String, usize>,
    pub sandbox_true: usize,
    pub sandbox_false: usize,
    pub session_id: Option<String>,
    /// `--max-ai-credits`, from the `session.start` event.
    pub cap: Option<u64>,
    /// The last `Session limits:` message says that the next model call is final.
    pub limits_final: bool,
    /// The `result` event's exit code. `None`: no `result` event, so the process was killed.
    pub exit_code: Option<i64>,
    /// AI credits used at the last `session.usage_checkpoint`.
    pub credits: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stop {
    Done,
    Cap,
    Error,
    Killed,
}

impl Stop {
    pub fn as_str(self) -> &'static str {
        match self {
            Stop::Done => "done",
            Stop::Cap => "cap",
            Stop::Error => "error",
            Stop::Killed => "killed",
        }
    }
}

impl Events {
    /// Why the run ended, by the order that `gopola weight` uses. `used` is the credits from the usage file; without
    /// it the last checkpoint's credits count.
    pub fn stop(&self, used: Option<f64>) -> Stop {
        let used = used.or(self.credits);
        let at_cap = self.limits_final || matches!((self.cap, used), (Some(cap), Some(u)) if u >= cap as f64);
        match self.exit_code {
            None => Stop::Killed,
            _ if at_cap => Stop::Cap,
            Some(0) => Stop::Done,
            Some(_) => Stop::Error,
        }
    }
}

pub fn events(text: &str) -> Events {
    let mut c = Events::default();
    for v in json_lines(text) {
        let d = &v["data"];
        match v["type"].as_str() {
            // the review is the last text with no tool request; a text with requests says what it reads next
            Some("assistant.message") if d["toolRequests"].as_array().is_none_or(Vec::is_empty) => {
                if let Some(t) = d["content"].as_str().filter(|t| !t.trim().is_empty()) {
                    c.review = Some(t.trim_start().to_string());
                }
            }
            Some("session.start") => {
                c.session_id = d["sessionId"].as_str().map(str::to_string);
                c.cap = d["sessionLimits"]["maxAiCredits"].as_u64();
            }
            Some("session.info") => {
                if let Some(m) = d["message"].as_str() {
                    if m.starts_with("Disabled tools:") {
                        c.disabled = Some(m.to_string());
                    } else if m.starts_with("Session limits:") {
                        c.limits_final = m.contains("the next model call is final");
                    }
                }
            }
            Some("session.usage_checkpoint") => c.credits = d["totalNanoAiu"].as_f64().map(|n| n / 1e9),
            Some("tool.execution_start") => {
                *c.tools.entry(d["toolName"].as_str().unwrap_or("?").to_string()).or_default() += 1;
            }
            Some("tool.execution_complete") => match &d["toolTelemetry"]["properties"]["sandboxApplied"] {
                Value::Bool(true) => c.sandbox_true += 1,
                Value::String(s) if s == "true" => c.sandbox_true += 1,
                Value::Bool(false) => c.sandbox_false += 1,
                Value::String(s) if s == "false" => c.sandbox_false += 1,
                _ => {}
            },
            Some("result") => {
                c.exit_code = v["exitCode"].as_i64();
                if c.session_id.is_none() {
                    c.session_id = v["sessionId"].as_str().map(str::to_string);
                }
            }
            _ => {}
        }
    }
    c
}

/// AI credits from the usage file: `totalNanoAiu / 10⁹`, a reading, as the CLI's billing help does not define the unit.
pub fn usage_credits(usage_json: &str) -> Option<f64> {
    serde_json::from_str::<Value>(usage_json).ok()?["totalNanoAiu"].as_f64().map(|n| n / 1e9)
}

/// The lines of `text` that are JSON, parsed. Any other line is skipped.
pub fn json_lines(text: &str) -> impl Iterator<Item = Value> + '_ {
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEALED: &str = include_str!("../tests/fixtures/copilot-events.jsonl");
    const CAPPED: &str = include_str!("../tests/fixtures/write-seat-cap.jsonl");
    const FINISHED: &str = include_str!("../tests/fixtures/write-seat-done.jsonl");
    const USAGE: &str = include_str!("../tests/fixtures/copilot-usage.json");

    #[test]
    fn events_give_the_review_the_disabled_tools_the_tools_and_the_sandbox() {
        let c = events(SEALED);
        // the last text message without tool requests; the one that says what it checks next is not the review
        assert!(c.review.as_deref().unwrap_or("").starts_with("### Spec Compliance"), "{:?}", c.review);
        assert!(c.disabled.as_deref().unwrap_or("").starts_with("Disabled tools: apply_patch, bash,"));
        let tools: Vec<_> = c.tools.iter().map(|(k, v)| format!("{k}×{v}")).collect();
        assert_eq!(tools, ["rg×2", "view×1"]);
        assert_eq!((c.sandbox_true, c.sandbox_false), (2, 0));
        let only_a_note = "{\"type\":\"assistant.message\",\"data\":{\"content\":\"I will read it.\",\"toolRequests\":[{\"name\":\"view\"}]}}";
        assert_eq!(events(only_a_note).review, None);
    }

    #[test]
    fn a_run_stopped_at_its_cap_gives_the_session_the_cap_the_credits_and_stop_cap() {
        let c = events(CAPPED);
        assert_eq!(c.session_id.as_deref(), Some("00000000-0000-4000-8000-000000000001"));
        assert_eq!(c.cap, Some(100));
        assert!(c.limits_final);
        assert_eq!(c.credits, Some(98.90212));
        assert_eq!(c.exit_code, Some(0));
        assert_eq!(c.stop(None), Stop::Cap);
    }

    #[test]
    fn a_run_that_finished_under_its_cap_is_done() {
        let c = events(FINISHED);
        assert_eq!((c.cap, c.limits_final, c.exit_code), (Some(60), false, Some(0)));
        assert_eq!(c.stop(None), Stop::Done);
        assert_eq!(c.stop(Some(17.4)), Stop::Done);
    }

    #[test]
    fn the_credits_of_the_usage_file_decide_when_they_reach_the_cap() {
        // no "next model call is final" line: the usage file's credits still show the cap was reached
        assert_eq!(events(FINISHED).stop(Some(60.0)), Stop::Cap);
    }

    #[test]
    fn a_run_with_no_result_event_was_killed_and_a_failed_exit_is_an_error() {
        let no_result: String = FINISHED.lines().filter(|l| !l.contains("\"type\":\"result\"")).collect::<Vec<_>>().join("\n");
        assert_eq!(events(&no_result).stop(None), Stop::Killed);
        let failed = FINISHED.replace("\"exitCode\":0", "\"exitCode\":1");
        assert_eq!(events(&failed).stop(None), Stop::Error);
    }

    #[test]
    fn the_usage_file_gives_credits_as_nano_aiu_over_a_billion() {
        assert_eq!(usage_credits(USAGE), Some(11.62481));
        assert_eq!(usage_credits("not json"), None);
        assert_eq!(usage_credits("{}"), None);
    }
}
