//! Reading the screen as text, for a surface no accessibility tree reaches (a hosted page inside an in-app
//! browser on iOS, where `idb ui describe-all` shows only `Application`). Apple Vision's text recogniser runs on a
//! screenshot PNG. Every box it returns is normalised to the image, so turning one into a tap needs only the
//! screen's size in points, never the screenshot's scale factor.
//! From simsignin's `src/ocr.rs` (32259ec); dev's `src/ocr.rs` (7f295ff) was a Fast-only copy of it.

use serde_json::{Value, json};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Text {
    pub s: String,
    /// Normalised to the image, origin top-left (Vision's own origin is bottom-left; flipped on read).
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Vision's two recognisers. `Accurate` (neural) compiles its detector once per new build of the binary —
/// 61–72 s for the first read on 2026-10-12, then ~0.3 s — so an install would open with a minute's wait;
/// `Fast` read the same synthetic screen in 3.7 s cold, 0.5 s warm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    Fast,
    Accurate,
}

/// What simsignin's iOS path reads with, settled on its device run.
pub const DEFAULT_LEVEL: Level = Level::Fast;

impl Text {
    pub fn cx(&self) -> f64 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f64 {
        self.y + self.h / 2.0
    }
}

/// The fixture format (`simsignin --ocr <png>` prints it): one object per line of text, rounded.
pub fn to_json(texts: &[Text]) -> String {
    let r = |v: f64| (v * 10000.0).round() / 10000.0;
    let rows: Vec<Value> = texts
        .iter()
        .map(|t| json!({"s": t.s, "x": r(t.x), "y": r(t.y), "w": r(t.w), "h": r(t.h)}))
        .collect();
    serde_json::to_string_pretty(&rows).unwrap_or_default()
}

/// Reads the fixture format back.
pub fn parse_json(s: &str) -> Result<Vec<Text>, String> {
    let v: Value = serde_json::from_str(s).map_err(|e| format!("ocr json: {e}"))?;
    let rows = v.as_array().ok_or("ocr json: not an array")?;
    Ok(rows
        .iter()
        .map(|r| Text {
            s: r["s"].as_str().unwrap_or_default().to_string(),
            x: r["x"].as_f64().unwrap_or_default(),
            y: r["y"].as_f64().unwrap_or_default(),
            w: r["w"].as_f64().unwrap_or_default(),
            h: r["h"].as_f64().unwrap_or_default(),
        })
        .collect())
}

/// Top to bottom, then left to right, so a failure message reads the screen in order.
#[cfg(target_os = "macos")]
fn sort(texts: &mut [Text]) {
    texts.sort_by(|a, b| a.cy().total_cmp(&b.cy()).then(a.x.total_cmp(&b.x)));
}

/// The lines of text Vision reads on `png`, top to bottom.
#[cfg(target_os = "macos")]
pub fn recognize(png: &Path, level: Level) -> Result<Vec<Text>, String> {
    use objc2::AnyThread;
    use objc2::rc::Retained;
    use objc2_foundation::{NSArray, NSDictionary, NSString, NSURL};
    use objc2_vision::{
        VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
    };

    if !png.exists() {
        return Err(format!("no screenshot at {}", png.display()));
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&png.to_string_lossy()));
    // SAFETY: an empty options dictionary is the documented default.
    let handler = unsafe {
        VNImageRequestHandler::initWithURL_options(
            VNImageRequestHandler::alloc(),
            &url,
            &NSDictionary::new(),
        )
    };
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(match level {
        Level::Fast => VNRequestTextRecognitionLevel::Fast,
        Level::Accurate => VNRequestTextRecognitionLevel::Accurate,
    });
    // Language correction "fixes" an email address into words, the same failure as iOS autocorrect.
    request.setUsesLanguageCorrection(false);
    // Accurate: the first read by each new build compiles Vision's text detector (`Espresso::AOT::
    // MILCompilerForANE`, sampled 2026-10-12) into ~/Library/Caches/<exe name>/com.apple.e5rt.e5bundlecache/;
    // pinning every compute stage to the CPU did not avoid it (64.8 s), nor did the deprecated usesCPUOnly (64 s).
    let as_request: Retained<VNRequest> =
        Retained::into_super(Retained::into_super(request.clone()));
    handler
        .performRequests_error(&NSArray::from_retained_slice(&[as_request]))
        .map_err(|e| {
            format!(
                "Vision text recognition on {}: {}",
                png.display(),
                e.localizedDescription()
            )
        })?;
    let mut texts = Vec::new();
    if let Some(results) = request.results() {
        for obs in results.iter() {
            let Some(best) = obs.topCandidates(1).firstObject() else {
                continue;
            };
            // SAFETY: a plain property read on an observation Vision just produced.
            let bb = unsafe { obs.boundingBox() };
            texts.push(Text {
                s: best.string().to_string(),
                x: bb.origin.x,
                y: 1.0 - bb.origin.y - bb.size.height,
                w: bb.size.width,
                h: bb.size.height,
            });
        }
    }
    sort(&mut texts);
    Ok(texts)
}

/// On other targets, an error: Apple Vision exists only on macOS.
#[cfg(not(target_os = "macos"))]
pub fn recognize(_png: &Path, _level: Level) -> Result<Vec<Text>, String> {
    Err("reading the screen needs macOS (Apple Vision)".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tests/fixtures/ocr-synthetic.png`: drawn by `ocr-synthetic.swift` on an 804×1748 canvas (402×874 pt at 2x)
    /// with "Email address" centred at 591 pt and "Sign in" at 734 pt from the top.
    #[cfg(target_os = "macos")]
    #[test]
    fn vision_reads_the_synthetic_screen_with_a_top_left_origin() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ocr-synthetic.png");
        let texts = recognize(&p, Level::Fast).unwrap();
        let find = |s: &str| {
            texts
                .iter()
                .find(|t| t.s == s)
                .unwrap_or_else(|| panic!("no '{s}' in {texts:?}"))
        };
        let (email, sign_in) = (find("Email address"), find("Sign in"));
        assert!(
            (email.cy() * 874.0 - 591.0).abs() < 8.0,
            "Email address at {} pt",
            email.cy() * 874.0
        );
        assert!(
            (sign_in.cy() * 874.0 - 734.0).abs() < 8.0,
            "Sign in at {} pt",
            sign_in.cy() * 874.0
        );
        assert!((sign_in.cx() - 0.5).abs() < 0.03);
        // Sorted top to bottom.
        let order: Vec<&str> = texts.iter().map(|t| t.s.as_str()).collect();
        assert_eq!(order.last(), Some(&"Sign in"), "{order:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn texts_sort_top_to_bottom_then_left_to_right() {
        let t = |s: &str, x: f64, y: f64| Text {
            s: s.into(),
            x,
            y,
            w: 0.1,
            h: 0.02,
        };
        let mut texts = vec![
            t("bottom", 0.1, 0.8),
            t("top right", 0.6, 0.1),
            t("top left", 0.2, 0.1),
        ];
        sort(&mut texts);
        let order: Vec<&str> = texts.iter().map(|t| t.s.as_str()).collect();
        assert_eq!(order, ["top left", "top right", "bottom"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_missing_screenshot_is_an_error_not_an_empty_screen() {
        assert!(
            recognize(Path::new("/nonexistent/screen.png"), Level::Fast)
                .unwrap_err()
                .contains("no screenshot")
        );
    }

    #[test]
    fn json_round_trips() {
        let t = vec![Text {
            s: "Sign in".into(),
            x: 0.4,
            y: 0.6,
            w: 0.2,
            h: 0.03,
        }];
        assert_eq!(parse_json(&to_json(&t)).unwrap(), t);
    }
}
