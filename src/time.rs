// Durations rendered short, and an epoch-seconds instant turned into a
// countdown. An instant already in the past yields `None`, and the caller drops
// the countdown.

use std::time::SystemTime;

pub fn format_duration_from_ms(ms: u64) -> String {
    let total_minutes = ms / 60_000;
    match total_minutes {
        0 => "0m".to_owned(),
        m if m < 60 => format!("{}m", m),
        m => {
            let hours = m / 60;
            let minutes = m % 60;
            format!("{}h{}m", hours, minutes)
        }
    }
}

pub fn format_reset_countdown(reset_unix: u64) -> Option<String> {
    let now_unix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();

    if reset_unix <= now_unix {
        return None;
    }

    let remaining = reset_unix - now_unix;
    let total_minutes = remaining / 60;

    if total_minutes == 0 {
        return Some("<1m".to_owned());
    }

    let days = total_minutes / 1440;
    let hours = (total_minutes % 1440) / 60;
    let minutes = total_minutes % 60;

    Some(if days > 0 {
        format!("{}d{}h", days, hours)
    } else if hours > 0 {
        format!("{}h{}m", hours, minutes)
    } else {
        format!("{}m", minutes)
    })
}

pub fn parse_duration_to_minutes(duration_str: &str) -> u64 {
    if duration_str == "0m" {
        return 0;
    }

    match duration_str.find('h') {
        Some(h_pos) => {
            let hours = duration_str[..h_pos].parse::<u64>().unwrap_or(0) * 60;
            let minutes = duration_str
                .rfind('m')
                .and_then(|m_pos| duration_str[h_pos + 1..m_pos].parse::<u64>().ok())
                .unwrap_or(0);
            hours + minutes
        }
        None => duration_str
            .find('m')
            .and_then(|m_pos| duration_str[..m_pos].parse::<u64>().ok())
            .unwrap_or(0),
    }
}
