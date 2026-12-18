//! Dates: today's, a day count's, and the UTC time the registry writes
//! (moved from gp-cli's game_new.rs and registry.rs, which re-export them).

use std::process::Command;

use anyhow::{Context as _, Result};

/// Today's date in UTC, `YYYY-MM-DD`, for the evidence lines.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    date_of_days((secs / 86_400) as i64)
}

/// The date `days` after 1970-01-01, `YYYY-MM-DD`.
pub fn date_of_days(days: i64) -> String {
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The UTC time, whole seconds, in the registry's RFC 3339 form.
pub fn utc(after_days: u32) -> Result<String> {
    let o = Command::new("date")
        .args([
            "-u",
            "-v",
            &format!("+{after_days}d"),
            "+%Y-%m-%dT%H:%M:%SZ",
        ])
        .output();
    let o = match o {
        Ok(o) if o.status.success() => o,
        _ => Command::new("date")
            .args([
                "-u",
                "-d",
                &format!("+{after_days} days"),
                "+%Y-%m-%dT%H:%M:%SZ",
            ])
            .output()
            .context("running date")?,
    };
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
}
