use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::SystemTime;

const BIN: &str = env!("CARGO_BIN_EXE_statusline");

#[test]
fn help_succeeds() {
    let out = Command::new(BIN).arg("--help").output().unwrap();

    assert!(out.status.success(), "--help exited {:?}", out.status);
}

#[test]
fn version_flag_prints_name_and_version() {
    let out = Command::new(BIN).arg("-v").output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();

    assert!(out.status.success());
    assert!(
        stdout.starts_with(concat!("statusline ", env!("CARGO_PKG_VERSION"))),
        "unexpected version output: {stdout:?}"
    );
}

#[test]
fn unknown_flag_is_rejected() {
    let out = Command::new(BIN).arg("--bogus").output().unwrap();

    assert_eq!(out.status.code(), Some(2));
    assert!(!out.stderr.is_empty());
}

fn render(payload: &str, tmpdir: &Path) -> String {
    let mut child = Command::new(BIN)
        .env("NO_COLOR", "1")
        .env("TMPDIR", tmpdir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();

    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}

// The payload carries no session_id, so the duration comes from the cost block
// and the session file is never written. The line does not use every field; the
// extras show that unknown keys are harmless. The second run stands in for a
// session start, before Claude Code has rate limits to report.
#[test]
fn payload_renders_full_line_and_remembers_rate_limits() {
    let tmpdir = std::env::temp_dir().join(format!("statusline-cli-{}", std::process::id()));
    std::fs::create_dir_all(&tmpdir).unwrap();

    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    // The extra 30 seconds keeps each countdown's last minute stable while the
    // test runs.
    let at = |offset: u64| now + offset + 30;
    let rate_limits = format!(
        r#""rate_limits": {{
            "five_hour": {{ "used_percentage": 23.4, "resets_at": {five} }},
            "seven_day": {{ "used_percentage": 41.2, "resets_at": {seven} }}
        }},"#,
        five = at(2 * 3_600 + 10 * 60),
        seven = at(3 * 86_400 + 13 * 3_600),
    );
    let payload = |rate_limits: &str| {
        format!(
            r#"{{
            {rate_limits}
            "model": {{ "display_name": "Claude Opus 5.5" }},
            "effort": {{ "level": "high" }},
            "context_window": {{
                "total_input_tokens": 18000,
                "total_output_tokens": 197,
                "context_window_size": 200000,
                "used_percentage": 9
            }},
            "cost": {{ "total_duration_ms": 7500000 }},
            "prompt_cache": {{
                "warm": true,
                "caching_observed": true,
                "ttl": "1h",
                "expires_at": {cache},
                "requests": 14,
                "misses": 2,
                "hit_ratio": 0.91
            }},
            "spend_limit": {{ "used_percentage": 10 }}
        }}"#,
            cache = at(54 * 60),
        )
    };
    let expected = "Opus 5.5 \u{276F} high \u{276F} 9% \u{276F} 2h5m \u{276F} 18k/197 \u{276F} 91% (54m) \u{276F} 5h:23% (2h10m) \u{276F} 7d:41% (3d13h)";

    let fresh = render(&payload(&rate_limits), &tmpdir);
    let remembered = render(&payload(""), &tmpdir);
    let _ = std::fs::remove_dir_all(&tmpdir);

    assert_eq!(fresh, expected);
    assert_eq!(remembered, expected);
}

// Claude Code invokes the binary with no arguments and reads only stdout, so bad
// input must not surface as an error.
#[test]
fn unreadable_stdin_exits_zero_without_stderr() {
    let mut child = Command::new(BIN)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"not json").unwrap();
    let out = child.wait_with_output().unwrap();

    assert!(out.status.success());
    assert!(
        out.stderr.is_empty(),
        "wrote to stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
