//! The certified power-curve lookup of BilAReM 3.2.2.1: regulated, not physics.

use rust_decimal::{Decimal, RoundingStrategy};

use crate::error::{Chapter, Error, Result};
use crate::num;

/// How a quarter hour's theoretical output is formed from several wind-speed samples
/// (open question Q1: "mean of what"). There is no default: both parties must name the
/// same reading.
///
/// For the simplified method the data carry one speed per quarter hour (3.2.2.2: "für
/// jede Viertelstunde"), where both readings agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum Averaging {
    /// The curve at the quarter-hour mean wind speed.
    CurveAtMeanSpeed,
    /// The mean of the curve's values at each sample.
    MeanOfCurve,
}

/// A certified power curve (Anlage 2 Nr. 5 EEG 2023, or the FGW TR 6 Anhang C substitute
/// curve while none is certified), as published, with its cut-in and cut-out speeds.
///
/// ```
/// use bilarem::wind::CertifiedCurve;
/// use rust_decimal_macros::dec;
///
/// let curve = CertifiedCurve::new(&[(dec!(5.0), dec!(500)), (dec!(6.0), dec!(800))], dec!(3), dec!(25))?;
/// // 5.37 m/s is taken at 5.4 m/s (0.1 m/s resolution), then linear: 500 + 0.4 × 300.
/// assert_eq!(curve.theoretical_kw(dec!(5.37))?, dec!(620));
/// # Ok::<(), bilarem::Error>(())
/// ```
#[doc(alias = "Leistungskennlinie")]
#[doc(alias = "zertifizierte Leistungskennlinie")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CertifiedCurve {
    points: Vec<(Decimal, Decimal)>,
    cut_in_ms: Decimal,
    cut_out_ms: Decimal,
}

impl CertifiedCurve {
    /// A curve from its published points `(m/s, kW)`, cut-in and cut-out speeds.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCurve`] for fewer than two points, speeds not strictly increasing,
    /// a negative speed or power, or cut-in not below cut-out.
    pub fn new(points: &[(Decimal, Decimal)], cut_in_ms: Decimal, cut_out_ms: Decimal) -> Result<Self> {
        if points.len() < 2 {
            return Err(Error::InvalidCurve { reason: "fewer than two points" });
        }
        if points.iter().any(|&(v, p)| v.is_sign_negative() || p.is_sign_negative()) {
            return Err(Error::InvalidCurve { reason: "a negative speed or power" });
        }
        if points.windows(2).any(|w| matches!(w, [a, b] if a.0 >= b.0)) {
            return Err(Error::InvalidCurve { reason: "speeds not strictly increasing" });
        }
        if cut_in_ms.is_sign_negative() || cut_in_ms >= cut_out_ms {
            return Err(Error::InvalidCurve { reason: "cut-in not below cut-out" });
        }
        Ok(Self { points: points.to_vec(), cut_in_ms, cut_out_ms })
    }

    /// The published points `(m/s, kW)`.
    #[must_use]
    pub fn points(&self) -> &[(Decimal, Decimal)] {
        &self.points
    }

    /// Cut-in speed, m/s.
    #[must_use]
    pub const fn cut_in_ms(&self) -> Decimal {
        self.cut_in_ms
    }

    /// Cut-out speed, m/s.
    #[must_use]
    pub const fn cut_out_ms(&self) -> Decimal {
        self.cut_out_ms
    }

    /// Whether `speed_ms` lies within cut-in and cut-out (the range of the curve,
    /// 3.2.3.2), after rounding to 0.1 m/s.
    #[must_use]
    pub fn covers(&self, speed_ms: Decimal) -> bool {
        let v = to_tenth(speed_ms);
        self.cut_in_ms <= v && v <= self.cut_out_ms
    }

    /// `P_theo` at one wind speed (BilAReM 3.2.2.1).
    ///
    /// **Rule**: the speed is taken at 0.1 m/s (the text's minimum resolution; rounded
    /// half away from zero); between published points the curve is "linear zu
    /// interpolieren"; 0 below cut-in and above cut-out; below the first published point
    /// 0; from the last point to cut-out the last point's power.
    ///
    /// # Errors
    ///
    /// [`Error::Negative`] for a negative speed; [`Error::Overflow`].
    pub fn theoretical_kw(&self, speed_ms: Decimal) -> Result<Decimal> {
        let ch = Chapter::WIND_EXACT;
        let v = to_tenth(num::non_negative(speed_ms, "speed_ms")?);
        if v < self.cut_in_ms || v > self.cut_out_ms {
            return Ok(Decimal::ZERO);
        }
        let upper = self.points.iter().position(|&(s, _)| s >= v);
        let (lo, hi) = match upper {
            None => return Ok(self.points.last().map_or(Decimal::ZERO, |p| p.1)),
            Some(0) => {
                let first = self.points.first().copied().unwrap_or_default();
                return Ok(if first.0 == v { first.1 } else { Decimal::ZERO });
            }
            Some(i) => match (self.points.get(i.saturating_sub(1)), self.points.get(i)) {
                (Some(lo), Some(hi)) => (*lo, *hi),
                _ => return Ok(Decimal::ZERO),
            },
        };
        if hi.0 == v {
            return Ok(hi.1);
        }
        // p_lo + (p_hi − p_lo) × (v − v_lo) ÷ (v_hi − v_lo), multiplying first.
        let rise = num::mul(num::sub(hi.1, lo.1, ch)?, num::sub(v, lo.0, ch)?, ch)?;
        num::add(lo.1, num::div(rise, num::sub(hi.0, lo.0, ch)?, "speed step", ch)?, ch)
    }

    /// `P_theo,i` of a quarter hour from several speed samples, by the named reading.
    ///
    /// # Errors
    ///
    /// [`Error::NoSamples`] for no samples; as [`CertifiedCurve::theoretical_kw`].
    pub fn quarter_hour_kw(&self, speeds_ms: &[Decimal], averaging: Averaging) -> Result<Decimal> {
        let ch = Chapter::WIND_EXACT;
        match averaging {
            Averaging::CurveAtMeanSpeed => self.theoretical_kw(num::mean(speeds_ms.iter().copied(), ch)?),
            Averaging::MeanOfCurve => {
                let values = speeds_ms.iter().map(|&v| self.theoretical_kw(v)).collect::<Result<Vec<_>>>()?;
                num::mean(values, ch)
            }
        }
    }
}

fn to_tenth(v: Decimal) -> Decimal {
    v.round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero)
}
