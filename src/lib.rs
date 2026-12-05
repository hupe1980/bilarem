#![no_std]
#![doc = include_str!("../README.md")]

/// Whether a day can be the effective date of an assignment to the planned-value model
/// (Planwertmodell).
///
/// BilAReM chapter 2.3.2: an assignment takes effect "nur zum 01.01., 01.04., 01.07.
/// oder 01.10. eines Jahres". `month` is 1–12 and `day` the day of the month; anything
/// else, including an impossible date, is not an effective date.
///
/// ```
/// use bilarem::is_planned_value_effective_date;
///
/// assert!(is_planned_value_effective_date(7, 1)); // 1 July
/// assert!(!is_planned_value_effective_date(7, 2));
/// assert!(!is_planned_value_effective_date(2, 1)); // 1 February is not a quarter start
/// ```
#[must_use]
pub const fn is_planned_value_effective_date(month: u8, day: u8) -> bool {
    day == 1 && matches!(month, 1 | 4 | 7 | 10)
}

#[cfg(test)]
mod tests {
    use super::is_planned_value_effective_date;

    #[test]
    fn exactly_four_days_a_year() {
        let mut count = 0;
        for month in 0..=13 {
            for day in 0..=32 {
                if is_planned_value_effective_date(month, day) {
                    count += 1;
                }
            }
        }
        assert_eq!(count, 4);
    }

    #[test]
    fn out_of_range_is_not_an_effective_date() {
        assert!(!is_planned_value_effective_date(0, 1));
        assert!(!is_planned_value_effective_date(13, 1));
        assert!(!is_planned_value_effective_date(1, 0));
    }
}
