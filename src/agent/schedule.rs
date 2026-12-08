use cronexpr::{MakeTimestamp, parse_crontab};
use laravel::time::Timestamp;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ScheduleError {
    #[error("unrecognized schedule '{0}': use 5-field cron or phrases like 'every weekday at 8:00 AM'")]
    Unrecognized(String),
    #[error("invalid cron or timezone: {0}")]
    InvalidCron(String),
    #[error("failed to compute next run: {0}")]
    NextRun(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSchedule {
    pub cron: String,
    pub timezone: String,
}

pub fn parse_schedule(raw_input: &str, raw_timezone: &str) -> Result<ParsedSchedule, ScheduleError> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err(ScheduleError::Unrecognized(raw_input.to_owned()));
    }

    let timezone = if raw_timezone.trim().is_empty() {
        "UTC".to_owned()
    } else {
        raw_timezone.trim().to_owned()
    };

    let cron = if looks_like_five_field_cron(trimmed) {
        trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        parse_natural_language(trimmed).ok_or_else(|| ScheduleError::Unrecognized(trimmed.to_owned()))?
    };

    parse_crontab(&format!("{cron} {timezone}")).map_err(|err| ScheduleError::InvalidCron(err.to_string()))?;

    Ok(ParsedSchedule { cron, timezone })
}

pub fn compute_next_run(cron: &str, timezone: &str, after: Timestamp) -> Result<Timestamp, ScheduleError> {
    let crontab =
        parse_crontab(&format!("{cron} {timezone}")).map_err(|err| ScheduleError::InvalidCron(err.to_string()))?;

    let start = MakeTimestamp::from_second(after.as_second()).map_err(|err| ScheduleError::NextRun(err.to_string()))?;

    let next_zoned = crontab
        .find_next(start)
        .map_err(|err| ScheduleError::NextRun(err.to_string()))?;

    Timestamp::from_second(next_zoned.timestamp().as_second()).map_err(|err| ScheduleError::NextRun(err.to_string()))
}

fn looks_like_five_field_cron(input: &str) -> bool {
    let parts: Vec<&str> = input.split_whitespace().collect();
    if parts.len() != 5 {
        return false;
    }

    parts.iter().all(|part| {
        part.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'*' | b'/' | b',' | b'-'))
    })
}

fn parse_natural_language(input: &str) -> Option<String> {
    let normalized = input
        .to_ascii_lowercase()
        .replace(',', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    if normalized == "hourly" || normalized == "every hour" {
        return Some("0 * * * *".to_owned());
    }

    if normalized == "every morning" {
        return Some("0 8 * * *".to_owned());
    }

    if normalized == "every evening" {
        return Some("0 18 * * *".to_owned());
    }

    if let Some(rest) = normalized.strip_prefix("every ") {
        let tokens: Vec<&str> = rest.split_whitespace().collect();
        if tokens.len() == 2
            && let Ok(n) = tokens[0].parse::<u32>()
        {
            if (tokens[1] == "minute" || tokens[1] == "minutes" || tokens[1] == "min" || tokens[1] == "mins")
                && (1..=59).contains(&n)
            {
                return Some(if n == 1 {
                    "* * * * *".to_owned()
                } else {
                    format!("*/{n} * * * *")
                });
            }
            if (tokens[1] == "hour" || tokens[1] == "hours" || tokens[1] == "hr" || tokens[1] == "hrs")
                && (1..=23).contains(&n)
            {
                return Some(if n == 1 {
                    "0 * * * *".to_owned()
                } else {
                    format!("0 */{n} * * *")
                });
            }
        }
    }

    let (period_part, time_part) = match normalized.split_once(" at ") {
        Some((left, right)) => (left.trim(), Some(right.trim())),
        None => (normalized.as_str(), None),
    };

    let (hour, minute) = match time_part {
        Some(t) => parse_time_of_day(t)?,
        None => (8, 0),
    };

    match period_part {
        "daily" | "every day" | "everyday" | "every morning" | "every evening" => {
            return Some(format!("{minute} {hour} * * *"));
        }
        "weekdays" | "every weekday" | "every weekdays" => {
            return Some(format!("{minute} {hour} * * 1-5"));
        }
        "weekends" | "every weekend" | "every weekends" => {
            return Some(format!("{minute} {hour} * * 0,6"));
        }
        "monthly" | "every month" | "first of the month" | "monthly on the 1st" => {
            return Some(format!("{minute} {hour} 1 * *"));
        }
        _ => {}
    }

    let cleaned_day = period_part
        .strip_prefix("every ")
        .unwrap_or(period_part)
        .trim_end_matches('s');

    if let Some(dow) = parse_weekday(cleaned_day) {
        return Some(format!("{minute} {hour} * * {dow}"));
    }

    if let Some(day_str) = period_part
        .strip_prefix("monthly on the ")
        .or_else(|| period_part.strip_prefix("monthly on "))
    {
        let digits: String = day_str.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(dom) = digits.parse::<u32>()
            && (1..=31).contains(&dom)
        {
            return Some(format!("{minute} {hour} {dom} * *"));
        }
    }

    None
}

fn parse_weekday(word: &str) -> Option<u8> {
    match word {
        "sun" | "sunday" => Some(0),
        "mon" | "monday" => Some(1),
        "tue" | "tues" | "tuesday" => Some(2),
        "wed" | "wednesday" => Some(3),
        "thu" | "thur" | "thurs" | "thursday" => Some(4),
        "fri" | "friday" => Some(5),
        "sat" | "saturday" => Some(6),
        _ => None,
    }
}

fn parse_time_of_day(raw: &str) -> Option<(u32, u32)> {
    let cleaned = raw.trim().to_ascii_lowercase();
    if cleaned == "noon" {
        return Some((12, 0));
    }
    if cleaned == "midnight" {
        return Some((0, 0));
    }

    let (meridiem, core) = if let Some(s) = cleaned.strip_suffix("am") {
        (Some("am"), s.trim())
    } else if let Some(s) = cleaned.strip_suffix("pm") {
        (Some("pm"), s.trim())
    } else {
        (None, cleaned.as_str())
    };

    let (hour_raw, minute) = match core.split_once(':') {
        Some((h, m)) => (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?),
        None => (core.parse::<u32>().ok()?, 0),
    };

    if minute > 59 {
        return None;
    }

    let hour = match meridiem {
        Some("am") => {
            if !(1..=12).contains(&hour_raw) {
                return None;
            }
            if hour_raw == 12 { 0 } else { hour_raw }
        }
        Some("pm") => {
            if !(1..=12).contains(&hour_raw) {
                return None;
            }
            if hour_raw == 12 { 12 } else { hour_raw + 12 }
        }
        None => {
            if hour_raw > 23 {
                return None;
            }
            hour_raw
        }
        _ => unreachable!(),
    };

    Some((hour, minute))
}
