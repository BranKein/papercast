use std::mem::MaybeUninit;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn parse_utc(value: &str) -> Option<SystemTime> {
    let value = value
        .strip_suffix('Z')
        .or_else(|| value.strip_suffix("+00:00"))?;
    let bytes = value.as_bytes();
    let fraction = bytes.get(19..)?;
    if [bytes[4], bytes[7], bytes[10], bytes[13], bytes[16]] != *b"--T::" {
        return None;
    }
    let number = |digits: &[u8]| {
        digits.iter().try_fold(0_i64, |number, &digit| {
            digit
                .is_ascii_digit()
                .then(|| number * 10 + i64::from(digit - b'0'))
        })
    };
    let year = number(&bytes[..4])?;
    let month = number(&bytes[5..7])?;
    let day = number(&bytes[8..10])?;
    let hour = number(&bytes[11..13])?;
    let minute = number(&bytes[14..16])?;
    let second = number(&bytes[17..19])?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return None,
    };
    if year == 0 || !(1..=month_days).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let nanos = match fraction {
        [] => 0,
        [b'.', digits @ ..] if (1..=9).contains(&digits.len()) => {
            number(digits)? as u32 * 10_u32.pow(9 - digits.len() as u32)
        }
        _ => return None,
    };
    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    let time = if seconds < 0 {
        UNIX_EPOCH.checked_sub(Duration::from_secs(seconds.unsigned_abs()))?
    } else {
        UNIX_EPOCH.checked_add(Duration::from_secs(seconds as u64))?
    };
    time.checked_add(Duration::from_nanos(u64::from(nanos)))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Start the year in March so leap day is at the end.
    let year = year - i64::from(month <= 2);
    let era = year / 400;
    let year_of_era = year % 400;
    let month = (month + 9) % 12;
    let day_of_year = (153 * month + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

pub fn format_local(time: SystemTime) -> Option<String> {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => i128::from(duration.as_secs()),
        Err(error) => {
            let duration = error.duration();
            -i128::from(duration.as_secs()) - i128::from(duration.subsec_nanos() != 0)
        }
    };
    let seconds = libc::time_t::try_from(seconds).ok()?;
    let mut local = MaybeUninit::<libc::tm>::uninit();
    // localtime_r writes to this buffer and returns null on failure.
    let local = unsafe { libc::localtime_r(&seconds, local.as_mut_ptr()).as_ref()? };
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.tm_year + 1900,
        local.tm_mon + 1,
        local.tm_mday,
        local.tm_hour,
        local.tm_min
    ))
}

/// "YYYY-MM-DD HH:MM" in this Mac's time zone; unreadable text is kept as is.
pub fn local_label(value: &str) -> String {
    parse_utc(value)
        .and_then(format_local)
        .unwrap_or_else(|| value.to_owned())
}

/// Local "HH:MM", or "–" for unreadable text.
pub fn local_clock(value: &str) -> String {
    parse_utc(value)
        .and_then(format_local)
        .and_then(|label| label.get(11..).map(str::to_owned))
        .unwrap_or_else(|| "–".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_utc_in_local_time_and_keeps_unreadable_text() {
        let utc = "2026-12-06T18:50:00Z";
        let label = format_local(parse_utc(utc).unwrap()).unwrap();
        assert_eq!(local_label(utc), label);
        assert_eq!(local_clock(utc), label[11..]);
        assert_eq!(local_label("later"), "later");
        assert_eq!(local_clock("later"), "–");
    }

    #[test]
    fn parses_utc_with_or_without_fractions() {
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(UNIX_EPOCH));
        assert_eq!(
            parse_utc("1970-01-01T00:00:01.123456+00:00"),
            Some(UNIX_EPOCH + Duration::new(1, 123_456_000))
        );
        assert_eq!(
            parse_utc("1969-12-31T23:59:59.5Z"),
            Some(UNIX_EPOCH - Duration::from_millis(500))
        );
        assert_eq!(
            parse_utc("2028-02-29T00:00:00Z"),
            Some(UNIX_EPOCH + Duration::from_secs(1_835_395_200))
        );
    }

    #[test]
    fn rejects_invalid_or_non_utc_values() {
        for invalid in [
            "",
            "1970-1-01T00:00:00Z",
            "1970-01-01T00:00:00.Z",
            "1970-01-01T00:00:00.abcZ",
            "1970-01-01T00:00:00+09:00",
            "1900-02-29T00:00:00Z",
            "2028-02-30T00:00:00Z",
            "2028-02-29T24:00:00Z",
            "2028-02-29T00:60:00Z",
        ] {
            assert_eq!(parse_utc(invalid), None, "{invalid}");
        }
    }
}
