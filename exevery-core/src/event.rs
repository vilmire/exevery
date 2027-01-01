use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(tag = "type")]
pub enum Event<'a> {
    #[serde(rename = "action_started")]
    ActionStarted {
        action: &'a str,
        instance_id: &'a str,
    },
    #[serde(rename = "log")]
    Log { stream: &'a str, message: &'a str },
    #[serde(rename = "artifact")]
    Artifact { kind: &'a str, path: &'a str },
    #[serde(rename = "action_finished")]
    ActionFinished {
        action: &'a str,
        status: &'a str,
        exit_code: i32,
    },
}

pub fn emit<T: Serialize>(event: &T) -> Result<()> {
    serde_json::to_writer(std::io::stdout(), event)?;
    println!();
    Ok(())
}

/// A time as JSON shows it, such as `2025-01-31T10:00:00Z`.
pub fn format_utc_iso8601(epoch_s: u64) -> String {
    let days = (epoch_s / 86_400) as i64;
    let rem = epoch_s % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}
