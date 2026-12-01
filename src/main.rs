// Claude Code's statusline: a JSON payload on stdin, one line on stdout.
//
// Claude Code reads only stdout and re-runs this on every turn, so the binary
// never fails visibly and never blocks — a component with nothing to say is
// left out rather than reported as an error.
//
// The split: `render` owns the line and its colour vocabulary, `time` owns
// durations and the countdowns to a rate-limit reset or cache expiry. What is
// left here is the payload's shape and the two pieces of state the payload
// cannot supply: the session clock, and the last rate limits seen, which fill
// the line at session start before Claude Code has any to report.

mod render;
mod time;

use anyhow::Result;
use clap::builder::styling::{AnsiColor, Styles};
use clap::{ArgAction, Parser};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::path::Path;
use std::time::SystemTime;

#[derive(Debug, Deserialize)]
struct StatuslineInput {
    model: Option<ModelInfo>,
    session_id: Option<String>,
    context_window: Option<ContextWindow>,
    cost: Option<CostInfo>,
    effort: Option<EffortInfo>,
    prompt_cache: Option<PromptCache>,
    rate_limits: Option<RateLimits>,
}

#[derive(Debug, Deserialize)]
struct ModelInfo {
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EffortInfo {
    level: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ContextWindow {
    total_input_tokens: Option<u64>,
    total_output_tokens: Option<u64>,
    context_window_size: Option<u64>,
    used_percentage: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct CostInfo {
    total_duration_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct PromptCache {
    warm: Option<bool>,
    expires_at: Option<u64>,
    requests: Option<u64>,
    hit_ratio: Option<f64>,
}

// Absent until the first API response and for accounts without a
// subscription; Claude Code also drops a window once its reset has passed.
#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct RateLimits {
    five_hour: Option<RateLimitWindow>,
    seven_day: Option<RateLimitWindow>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct RateLimitWindow {
    used_percentage: Option<f64>,
    resets_at: Option<u64>,
}

#[derive(Debug, Deserialize, Serialize)]
struct SessionState {
    session_id: String,
    started_at_unix: u64,
}

const SESSION_STATE_PATH: &str = "/tmp/claude-code-status-session.json";
const RATE_LIMITS_FILE: &str = "claude-code-status-rate-limits.json";

// `task install` sets STATUSLINE_DIRTY so a local build is distinguishable from
// a release carrying the same crate version.
const VERSION: &str = match option_env!("STATUSLINE_DIRTY") {
    Some(_) => concat!(env!("CARGO_PKG_VERSION"), "-dirty"),
    None => env!("CARGO_PKG_VERSION"),
};

const HELP_STYLES: Styles = Styles::styled()
    .header(AnsiColor::Green.on_default().bold())
    .usage(AnsiColor::Green.on_default().bold())
    .literal(AnsiColor::Cyan.on_default().bold())
    .placeholder(AnsiColor::Cyan.on_default());

#[derive(Parser)]
#[command(
    version = VERSION,
    disable_version_flag = true,
    about,
    styles = HELP_STYLES
)]
struct Cli {
    /// Print version
    #[arg(short, long, action = ArgAction::Version)]
    version: (),
}

fn main() {
    Cli::parse();
    let _ = run();
}

fn run() -> Result<()> {
    let mut input_data = String::new();
    io::stdin().read_to_string(&mut input_data)?;

    let input: StatuslineInput = serde_json::from_str(&input_data)?;
    let plain = std::env::var("NO_COLOR").is_ok();

    let model_name = extract_model_name(&input);
    let context_percentage = input
        .context_window
        .as_ref()
        .and_then(|cw| cw.used_percentage)
        .unwrap_or(0.0);
    let context_window_size = input
        .context_window
        .as_ref()
        .and_then(|cw| cw.context_window_size)
        .unwrap_or(0);

    let session_duration_ms = match input.session_id.as_deref() {
        Some(sid) => wall_clock_session_duration_ms(sid),
        None => input
            .cost
            .as_ref()
            .and_then(|c| c.total_duration_ms)
            .unwrap_or(0),
    };
    let session_duration = time::format_duration_from_ms(session_duration_ms);
    let token_metrics = format_token_metrics_from_json(&input);
    let rate_limits = match input.rate_limits {
        Some(limits) => {
            remember_rate_limits(&limits);
            Some(limits)
        }
        None => recall_rate_limits(),
    };

    let output = render::format_statusline(
        &render::Model {
            name: &model_name,
            effort: input.effort.as_ref().and_then(|e| e.level.as_deref()),
        },
        &render::Context {
            percentage: context_percentage,
            window_size: context_window_size,
        },
        &session_duration,
        &token_metrics,
        input.prompt_cache.as_ref(),
        rate_limits.as_ref(),
        plain,
    );
    println!("{}", output);
    Ok(())
}

fn extract_model_name(input: &StatuslineInput) -> String {
    input
        .model
        .as_ref()
        .and_then(|m| m.display_name.as_deref())
        .map(|name| name.trim_start_matches("Claude ").trim().to_owned())
        .unwrap_or_else(|| "Claude".to_owned())
}

fn wall_clock_session_duration_ms(session_id: &str) -> u64 {
    let now_unix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let existing: Option<SessionState> = std::fs::read_to_string(SESSION_STATE_PATH)
        .ok()
        .and_then(|data| serde_json::from_str(&data).ok());

    if let Some(state) = existing {
        if state.session_id == session_id {
            return now_unix.saturating_sub(state.started_at_unix) * 1000;
        }
    }

    let fresh = SessionState {
        session_id: session_id.to_owned(),
        started_at_unix: now_unix,
    };
    if let Ok(json) = serde_json::to_string(&fresh) {
        let tmp = format!("{}.tmp", SESSION_STATE_PATH);
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, SESSION_STATE_PATH);
        }
    }
    0
}

fn read_rate_limits(path: &Path) -> Option<RateLimits> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|data| serde_json::from_str(&data).ok())
}

// Claude Code re-runs the statusline every turn, so the file is only written
// when a figure moves.
fn remember_rate_limits(limits: &RateLimits) {
    let path = std::env::temp_dir().join(RATE_LIMITS_FILE);
    if read_rate_limits(&path).as_ref() == Some(limits) {
        return;
    }
    if let Ok(json) = serde_json::to_string(limits) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn recall_rate_limits() -> Option<RateLimits> {
    let saved = read_rate_limits(&std::env::temp_dir().join(RATE_LIMITS_FILE))?;
    let now_unix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(drop_expired_windows(saved, now_unix))
}

// A window past its reset holds the previous window's percentage, which would
// overstate what is used now.
fn drop_expired_windows(limits: RateLimits, now_unix: u64) -> RateLimits {
    let live = |window: Option<RateLimitWindow>| {
        window.filter(|w| w.resets_at.is_some_and(|reset| reset > now_unix))
    };
    RateLimits {
        five_hour: live(limits.five_hour),
        seven_day: live(limits.seven_day),
    }
}

fn format_token_metrics_from_json(input: &StatuslineInput) -> String {
    let (input_tokens, output_tokens) = input
        .context_window
        .as_ref()
        .map(|cw| {
            (
                cw.total_input_tokens.unwrap_or(0),
                cw.total_output_tokens.unwrap_or(0),
            )
        })
        .unwrap_or((0, 0));

    format!(
        "{}/{}",
        render::format_token_value(input_tokens),
        render::format_token_value(output_tokens)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembered_rate_limits_drop_windows_already_reset() {
        let window = |used: f64, resets_at: u64| RateLimitWindow {
            used_percentage: Some(used),
            resets_at: Some(resets_at),
        };
        let saved = RateLimits {
            five_hour: Some(window(80.0, 100)),
            seven_day: Some(window(41.0, 101)),
        };

        assert_eq!(
            drop_expired_windows(saved, 100),
            RateLimits {
                five_hour: None,
                seven_day: Some(window(41.0, 101)),
            }
        );
    }
}
