//! The one door for binary floats: physics crates and SCADA exports hand over
//! `f64`; the rules take exact decimals. Both parties convert the same way: the shortest
//! decimal form of the float, rounded once, half away from zero (power to 1 W, irradiance
//! to 0.1 W/m², wind speed to 0.01 m/s).

use rust_decimal::{Decimal, RoundingStrategy};

use crate::error::{Error, Result};

/// A power in kW from an `f64`, to 1 W (3 decimals of kW), half away from zero.
///
/// The float's shortest decimal representation is taken first (the one Rust prints), so
/// `1.0005` becomes `1.001`, not the binary neighbour below it.
///
/// ```
/// use rust_decimal_macros::dec;
///
/// assert_eq!(bilarem::input::kw(1234.5675)?, dec!(1234.568));
/// assert!(bilarem::input::kw(f64::NAN).is_err());
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::NotFinite`] for NaN, infinities and magnitudes beyond a decimal.
pub fn kw(value: f64) -> Result<Decimal> {
    convert(value, 3, "kw")
}

/// An irradiance in kW/m² from an `f64`, to 0.1 W/m² (4 decimals of kW/m²), half away
/// from zero.
///
/// # Errors
///
/// [`Error::NotFinite`] for NaN, infinities and magnitudes beyond a decimal.
pub fn kw_per_m2(value: f64) -> Result<Decimal> {
    convert(value, 4, "kw_per_m2")
}

/// A wind speed in m/s from an `f64`, to 0.01 m/s, half away from zero: finer than the
/// 0.1 m/s [`CertifiedCurve`](crate::wind::CertifiedCurve) reads at, so a Wind-Bin mean
/// of many samples keeps its precision.
///
/// ```
/// use rust_decimal_macros::dec;
///
/// assert_eq!(bilarem::input::m_per_s(7.125)?, dec!(7.13));
/// assert!(bilarem::input::m_per_s(-0.5).is_err());
/// # Ok::<(), bilarem::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::NotFinite`] for NaN, infinities and magnitudes beyond a decimal;
/// [`Error::Negative`] below 0.
pub fn m_per_s(value: f64) -> Result<Decimal> {
    let speed = convert(value, 2, "speed_ms")?;
    if speed < Decimal::ZERO {
        return Err(Error::Negative { field: "speed_ms", value: speed });
    }
    Ok(speed.abs())
}

fn convert(value: f64, dp: u32, field: &'static str) -> Result<Decimal> {
    if !value.is_finite() {
        return Err(Error::NotFinite { field });
    }
    // Rust's `Display` for f64 is the shortest representation that round-trips, without
    // an exponent; a decimal parse then fails only beyond Decimal's range.
    let text = value.to_string();
    let exact: Decimal =
        text.parse().or_else(|_| Decimal::from_scientific(&text)).map_err(|_| Error::NotFinite { field })?;
    Ok(exact.round_dp_with_strategy(dp, RoundingStrategy::MidpointAwayFromZero))
}
