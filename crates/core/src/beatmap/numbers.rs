//! Number parsing and formatting that matches stable's (.NET) conventions.

/// Parses an integer field. Decimal values are truncated, as stable does.
pub fn int(s: &str) -> Option<i32> {
    let s = s.trim();
    s.parse::<i32>().ok().or_else(|| {
        let v = s.parse::<f64>().ok()?;
        (v.is_finite() && v.abs() < i32::MAX as f64).then_some(v as i32)
    })
}

pub fn float(s: &str) -> Option<f64> {
    s.trim().parse().ok()
}

/// Formats like .NET Framework's `double.ToString()`: at most 15 significant digits.
pub fn format(v: f64) -> String {
    let shortest = v.to_string();
    let digits = shortest.trim_start_matches(['-', '0', '.']).bytes().filter(u8::is_ascii_digit).count();
    if digits <= 15 || !v.is_finite() {
        return shortest;
    }
    format!("{v:.14e}").parse::<f64>().map_or(shortest, |r| r.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_with_fifteen_digits() {
        assert_eq!(format(60000.0 / 170.0), "352.941176470588");
        assert_eq!(format(-100.0), "-100");
        assert_eq!(format(0.7), "0.7");
        assert_eq!(format(1.0 / 3.0), "0.333333333333333");
    }

    #[test]
    fn integers_truncate() {
        assert_eq!(int("12.9"), Some(12));
        assert_eq!(int(" -3 "), Some(-3));
        assert_eq!(int("x"), None);
        assert_eq!(int("NaN"), None);
    }
}
