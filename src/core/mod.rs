//! Terminal-independent scanning, detection and cleaning engine.

pub mod caches;
pub mod cleaner;
pub mod detector;
pub mod scanner;
pub mod tree;

use std::time::{Duration, SystemTime};

/// Projects touched within this window are `[ACTIVE]` and locked from selection.
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(24 * 3600);

/// Default age after which an artifact counts as stale.
pub const DEFAULT_STALE: Duration = Duration::from_secs(30 * 86_400);

/// Formats a byte count with binary units, e.g. `1.4 GiB`.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Formats an integer with thousands separators, e.g. `412,551`.
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Time elapsed since `t`, clamped at zero for timestamps in the future.
pub fn age(now: SystemTime, t: Option<SystemTime>) -> Option<Duration> {
    t.map(|t| now.duration_since(t).unwrap_or(Duration::ZERO))
}

/// Formats an age as `2h ago`, `47d ago`, or `-` when unknown.
pub fn format_age(age: Option<Duration>) -> String {
    let Some(age) = age else {
        return "-".into();
    };
    match age.as_secs() {
        0..60 => "now".into(),
        s @ 60..3600 => format!("{}m ago", s / 60),
        s @ 3600..86_400 => format!("{}h ago", s / 3600),
        s @ 86_400..31_536_000 => format!("{}d ago", s / 86_400),
        s => format!("{}y ago", s / 31_536_000),
    }
}

/// Formats a threshold compactly, e.g. `30d` or `12h`.
pub fn format_threshold(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 86_400 && s.is_multiple_of(86_400) {
        format!("{}d", s / 86_400)
    } else if s >= 3600 && s.is_multiple_of(3600) {
        format!("{}h", s / 3600)
    } else {
        format!("{s}s")
    }
}

/// Parses `30d`, `12h`, `2w`, `90m`, `45s`; a bare number means days.
pub fn parse_duration(input: &str) -> Result<Duration, String> {
    let s = input.trim();
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let invalid = || format!("invalid age `{input}` (examples: 30d, 12h, 2w)");
    let n: u64 = num.parse().map_err(|_| invalid())?;
    let unit_secs = match unit {
        "" | "d" => 86_400,
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "w" => 604_800,
        _ => return Err(invalid()),
    };
    n.checked_mul(unit_secs)
        .map(Duration::from_secs)
        .ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration("30d"), Ok(Duration::from_secs(30 * 86_400)));
        assert_eq!(parse_duration("12h"), Ok(Duration::from_secs(12 * 3600)));
        assert_eq!(parse_duration("2w"), Ok(Duration::from_secs(14 * 86_400)));
        assert_eq!(parse_duration("7"), Ok(Duration::from_secs(7 * 86_400)));
        assert!(parse_duration("abc").is_err());
        assert!(parse_duration("3y").is_err());
        assert!(parse_duration("99999999999999999999d").is_err());
    }

    #[test]
    fn formats_values() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1536), "1.5 KiB");
        assert_eq!(format_size(3 * 1024 * 1024 * 1024), "3.0 GiB");
        assert_eq!(format_count(412_551), "412,551");
        assert_eq!(format_count(12), "12");
        assert_eq!(format_age(Some(Duration::from_secs(7200))), "2h ago");
        assert_eq!(
            format_age(Some(Duration::from_secs(47 * 86_400))),
            "47d ago"
        );
        assert_eq!(format_threshold(DEFAULT_STALE), "30d");
    }
}
