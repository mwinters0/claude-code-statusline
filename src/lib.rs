//! Renders the Claude Code status line from the JSON that Claude Code writes
//! to the command's stdin. See `docs/current-format.md` for the layout.

use serde::Deserialize;

// ---------------------------------------------------------------------------
// Input (every field optional: Claude Code omits many of them at times)

#[derive(Debug, Default, Deserialize)]
pub struct Input {
    pub model: Option<Model>,
    pub effort: Option<Effort>,
    pub context_window: Option<ContextWindow>,
    pub prompt_cache: Option<PromptCache>,
    pub rate_limits: Option<RateLimits>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Model {
    pub id: Option<String>,
    pub display_name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Effort {
    pub level: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ContextWindow {
    pub context_window_size: Option<f64>,
    pub used_percentage: Option<f64>,
    pub current_usage: Option<CurrentUsage>,
}

/// Older Claude Code versions sent a bare number here.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum CurrentUsage {
    Tokens(Usage),
    Total(f64),
}

#[derive(Debug, Default, Deserialize)]
pub struct Usage {
    #[serde(default, deserialize_with = "lenient::tokens")]
    pub input_tokens: f64,
    #[serde(default, deserialize_with = "lenient::tokens")]
    pub cache_creation_input_tokens: f64,
    #[serde(default, deserialize_with = "lenient::tokens")]
    pub cache_read_input_tokens: f64,
}

#[derive(Debug, Default, Deserialize)]
pub struct PromptCache {
    pub warm: Option<bool>,
    pub ttl: Option<String>,
    #[serde(default, deserialize_with = "lenient::epoch")]
    pub expires_at: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RateLimits {
    pub five_hour: Option<RateWindow>,
    pub seven_day: Option<RateWindow>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RateWindow {
    pub used_percentage: Option<f64>,
    #[serde(default, deserialize_with = "lenient::epoch")]
    pub resets_at: Option<i64>,
}

mod lenient {
    use serde::{Deserialize, Deserializer};

    /// A token count; null or missing counts as 0.
    pub fn tokens<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        Ok(Option::<f64>::deserialize(d)?.unwrap_or(0.0))
    }

    /// Unix epoch seconds, accepting integers or floats.
    pub fn epoch<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
        Ok(Option::<f64>::deserialize(d)?.map(|t| t as i64))
    }
}

// ---------------------------------------------------------------------------
// Colours (256-colour palette indices)

const MODEL: u8 = 59;
const LABEL: u8 = 242;
const CTX: u8 = 172;
const CACHED: u8 = 31;
const PERCENT: u8 = 179;
const TIMER: u8 = 179;
const RESET: u8 = 31;

const GROUP_SEP: &str = " | ";

fn paint(colour: u8, text: &str) -> String {
    format!("\x1b[38;5;{colour}m{text}\x1b[39m")
}

// ---------------------------------------------------------------------------
// Rendering

/// Render the status line. `now` is the current time in Unix epoch seconds.
pub fn render(input: &Input, now: i64) -> String {
    let groups = [
        model_group(input),
        context_group(input, now),
        five_hour_group(input, now),
        seven_day_group(input, now),
    ];
    groups
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(GROUP_SEP)
}

fn model_group(input: &Input) -> Option<String> {
    let model = input.model.as_ref()?;
    let name = model.display_name.as_deref().or(model.id.as_deref())?;
    // Drop a trailing parenthetical such as " (1M context)".
    let name = match name.rfind(" (") {
        Some(i) if name.ends_with(')') => &name[..i],
        _ => name,
    };
    let name = name.trim_end();
    let effort = input
        .effort
        .as_ref()
        .and_then(|e| e.level.as_deref())
        .and_then(effort_char);
    Some(match effort {
        Some(c) => paint(MODEL, &format!("{name} {c}")),
        None => paint(MODEL, name),
    })
}

/// One-character effort marker; unknown levels show nothing.
fn effort_char(level: &str) -> Option<char> {
    Some(match level {
        "low" => 'l',
        "medium" => 'm',
        "high" => 'h',
        "xhigh" => 'E',
        "max" => '!',
        _ => return None,
    })
}

/// `Ctx: 15.5k, Tc: 7k 🟢 59:54`
fn context_group(input: &Input, now: i64) -> Option<String> {
    let cw = input.context_window.as_ref();
    let mut parts = Vec::new();

    let usage = cw.and_then(|cw| cw.current_usage.as_ref());
    let ctx = match usage {
        Some(CurrentUsage::Tokens(u)) => {
            Some(u.input_tokens + u.cache_creation_input_tokens + u.cache_read_input_tokens)
        }
        Some(CurrentUsage::Total(n)) => Some(*n),
        None => cw.and_then(|cw| Some(cw.used_percentage? / 100.0 * cw.context_window_size?)),
    };
    let mut head = String::new();
    if let Some(ctx) = ctx {
        head.push_str(&paint(LABEL, "Ctx: "));
        head.push_str(&paint(CTX, &format_tokens(ctx)));
    }
    if let Some(CurrentUsage::Tokens(u)) = usage {
        if !head.is_empty() {
            head.push_str(", ");
        }
        let cached = u.cache_creation_input_tokens + u.cache_read_input_tokens;
        head.push_str(&paint(LABEL, "Tc: "));
        head.push_str(&paint(CACHED, &format_tokens(cached)));
    }
    if !head.is_empty() {
        parts.push(head);
    }
    if let Some(timer) = cache_timer(input.prompt_cache.as_ref(), now) {
        parts.push(paint(TIMER, &timer));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn cache_timer(pc: Option<&PromptCache>, now: i64) -> Option<String> {
    let pc = pc?;
    let ttl = pc.ttl.as_deref().and_then(parse_ttl).unwrap_or(3600);
    let remaining = match (pc.warm, pc.expires_at) {
        (Some(false), _) | (_, None) => 0,
        (_, Some(at)) => at - now,
    };
    if remaining <= 0 {
        return Some("❄️ COLD".to_string());
    }
    let pct = remaining as f64 / ttl as f64;
    let glyph = if pct > 0.5 {
        "🟢"
    } else if pct > 0.2 {
        "🟡"
    } else {
        "🔴"
    };
    Some(format!("{glyph} {}:{:02}", remaining / 60, remaining % 60))
}

/// Parse `"5m"`, `"1h"`, `"30s"` into seconds.
fn parse_ttl(s: &str) -> Option<i64> {
    let (num, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit())?);
    let n: i64 = num.parse().ok()?;
    let mult = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return None,
    };
    Some(n * mult).filter(|&t| t > 0)
}

/// `23.5% 2h2m`
fn five_hour_group(input: &Input, now: i64) -> Option<String> {
    let w = input.rate_limits.as_ref()?.five_hour.as_ref()?;
    usage_group(w, now, 5 * 3600, false, false)
}

/// `W:41.2% 3d11h19m`
fn seven_day_group(input: &Input, now: i64) -> Option<String> {
    let w = input.rate_limits.as_ref()?.seven_day.as_ref()?;
    let body = usage_group(w, now, 7 * 86_400, true, true)?;
    Some(format!("{}{body}", paint(LABEL, "W:")))
}

fn usage_group(w: &RateWindow, now: i64, window: i64, days: bool, compact: bool) -> Option<String> {
    let pct = w.used_percentage?.clamp(0.0, 100.0);
    let mut s = paint(PERCENT, &format_percent(pct, compact));
    if let Some(at) = w.resets_at {
        let remaining = (at - now).clamp(0, window);
        s.push(' ');
        s.push_str(&paint(RESET, &format_duration(remaining, days)));
    }
    Some(s)
}

// ---------------------------------------------------------------------------
// Number formatting

/// `999` → `999`, `15500` → `15.5k`, `1_600_000` → `1.6M`.
pub fn format_tokens(n: f64) -> String {
    if n >= 999_950.0 {
        format!("{:.1}M", n / 1e6)
    } else if n >= 1000.0 {
        format!("{:.1}k", n / 1e3)
    } else {
        format!("{}", n.round() as u64)
    }
}

/// One decimal place; `compact` trims a trailing `.0`.
pub fn format_percent(p: f64, compact: bool) -> String {
    let mut s = format!("{p:.1}");
    if compact && s.ends_with(".0") {
        s.truncate(s.len() - 2);
    }
    s.push('%');
    s
}

/// Compact `3d11h19m` / `2h2m`; zero parts are omitted, all-zero is `0m`.
pub fn format_duration(secs: i64, days: bool) -> String {
    let total_h = secs / 3600;
    let m = secs % 3600 / 60;
    let (d, h) = if days {
        (total_h / 24, total_h % 24)
    } else {
        (0, total_h)
    };
    let mut s = String::new();
    if d > 0 {
        s += &format!("{d}d");
    }
    if h > 0 {
        s += &format!("{h}h");
    }
    if m > 0 {
        s += &format!("{m}m");
    }
    if s.is_empty() {
        s.push_str("0m");
    }
    s
}

// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_738_425_000;

    fn strip(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for c in chars.by_ref() {
                    if c == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    fn fixture() -> Input {
        let mut v: serde_json::Value =
            serde_json::from_str(include_str!("../docs/statusline-input.example.json")).unwrap();
        v["prompt_cache"]["expires_at"] = (NOW + 3594).into();
        v["rate_limits"]["five_hour"]["resets_at"] = (NOW + 7380).into();
        v["rate_limits"]["seven_day"]["resets_at"] =
            (NOW + 3 * 86_400 + 11 * 3600 + 19 * 60 + 30).into();
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn full_fixture() {
        assert_eq!(
            strip(&render(&fixture(), NOW)),
            "Opus h | Ctx: 15.5k, Tc: 7.0k 🟢 59:54 | 23.5% 2h3m | W:41.2% 3d11h19m"
        );
    }

    #[test]
    fn colours() {
        let out = render(&fixture(), NOW);
        assert!(out.starts_with("\x1b[38;5;59mOpus h\x1b[39m | \x1b[38;5;242mCtx: \x1b[39m"));
        assert!(!out.contains('\u{a0}'));
    }

    #[test]
    fn empty_input() {
        assert_eq!(render(&Input::default(), NOW), "");
        let i: Input = serde_json::from_str("{}").unwrap();
        assert_eq!(render(&i, NOW), "");
    }

    #[test]
    fn early_session_without_usage_or_limits() {
        let i: Input = serde_json::from_str(
            r#"{"model":{"id":"claude-opus-5-5","display_name":"Opus (1M context)"},
                "context_window":{"current_usage":null,"used_percentage":null}}"#,
        )
        .unwrap();
        assert_eq!(strip(&render(&i, NOW)), "Opus");
    }

    #[test]
    fn legacy_numeric_current_usage() {
        let i: Input =
            serde_json::from_str(r#"{"context_window":{"current_usage":1234}}"#).unwrap();
        assert_eq!(strip(&render(&i, NOW)), "Ctx: 1.2k");
    }

    #[test]
    fn cache_states() {
        let pc = |warm, ttl: &str, exp| PromptCache {
            warm: Some(warm),
            ttl: Some(ttl.into()),
            expires_at: exp,
        };
        assert_eq!(
            cache_timer(Some(&pc(true, "1h", Some(NOW + 3000))), NOW).unwrap(),
            "🟢 50:00"
        );
        assert_eq!(
            cache_timer(Some(&pc(true, "1h", Some(NOW + 1000))), NOW).unwrap(),
            "🟡 16:40"
        );
        assert_eq!(
            cache_timer(Some(&pc(true, "5m", Some(NOW + 30))), NOW).unwrap(),
            "🔴 0:30"
        );
        assert_eq!(
            cache_timer(Some(&pc(true, "5m", Some(NOW - 1))), NOW).unwrap(),
            "❄️ COLD"
        );
        assert_eq!(
            cache_timer(Some(&pc(false, "5m", Some(NOW + 100))), NOW).unwrap(),
            "❄️ COLD"
        );
        assert_eq!(
            cache_timer(Some(&pc(true, "5m", None)), NOW).unwrap(),
            "❄️ COLD"
        );
        assert_eq!(cache_timer(None, NOW), None);
    }

    #[test]
    fn tokens() {
        assert_eq!(format_tokens(999.0), "999");
        assert_eq!(format_tokens(1000.0), "1.0k");
        assert_eq!(format_tokens(15_500.0), "15.5k");
        assert_eq!(format_tokens(999_949.0), "999.9k");
        assert_eq!(format_tokens(999_950.0), "1.0M");
        assert_eq!(format_tokens(1_600_000.0), "1.6M");
    }

    #[test]
    fn percents() {
        assert_eq!(format_percent(23.5, false), "23.5%");
        assert_eq!(format_percent(41.0, false), "41.0%");
        assert_eq!(format_percent(41.0, true), "41%");
        assert_eq!(format_percent(41.25, true), "41.2%");
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(0, true), "0m");
        assert_eq!(format_duration(59, false), "0m");
        assert_eq!(format_duration(7320, false), "2h2m");
        assert_eq!(format_duration(3600, false), "1h");
        assert_eq!(format_duration(26 * 3600, false), "26h");
        assert_eq!(format_duration(26 * 3600, true), "1d2h");
        assert_eq!(
            format_duration(3 * 86_400 + 11 * 3600 + 19 * 60, true),
            "3d11h19m"
        );
    }

    #[test]
    fn missing_reset_shows_percent_only() {
        let i: Input = serde_json::from_str(
            r#"{"rate_limits":{"five_hour":{"used_percentage":12},"seven_day":{"used_percentage":150,"resets_at":1}}}"#,
        )
        .unwrap();
        assert_eq!(strip(&render(&i, NOW)), "12.0% | W:100% 0m");
    }
}

#[cfg(test)]
mod lenient_tests {
    use super::*;

    #[test]
    fn nulls_and_float_timestamps() {
        let i: Input = serde_json::from_str(
            r#"{"model":{"display_name":"Opus"},
                "context_window":{"current_usage":{"input_tokens":100,"cache_read_input_tokens":null}},
                "prompt_cache":{"warm":true,"ttl":"5m","expires_at":1000.7},
                "rate_limits":{"five_hour":{"used_percentage":5,"resets_at":4600.9}}}"#,
        )
        .unwrap();
        assert_eq!(
            tests_strip(&render(&i, 1000 - 240)),
            "Opus | Ctx: 100, Tc: 0 🟢 4:00 | 5.0% 1h4m"
        );
    }

    fn tests_strip(s: &str) -> String {
        let mut out = String::new();
        let mut esc = false;
        for c in s.chars() {
            match (esc, c) {
                (false, '\x1b') => esc = true,
                (true, 'm') => esc = false,
                (false, c) => out.push(c),
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod effort_tests {
    use super::*;

    fn model_with(effort: &str) -> String {
        let i: Input =
            serde_json::from_str(&format!(r#"{{"model":{{"display_name":"Opus"}}{effort}}}"#))
                .unwrap();
        render(&i, 0)
    }

    #[test]
    fn effort_levels() {
        for (level, c) in [
            ("low", 'l'),
            ("medium", 'm'),
            ("high", 'h'),
            ("xhigh", 'E'),
            ("max", '!'),
        ] {
            assert_eq!(
                model_with(&format!(r#","effort":{{"level":"{level}"}}"#)),
                format!("\x1b[38;5;59mOpus {c}\x1b[39m")
            );
        }
    }

    #[test]
    fn effort_absent_or_unknown() {
        let plain = "\x1b[38;5;59mOpus\x1b[39m";
        assert_eq!(model_with(""), plain);
        assert_eq!(model_with(r#","effort":null"#), plain);
        assert_eq!(model_with(r#","effort":{"level":"turbo"}"#), plain);
    }
}
