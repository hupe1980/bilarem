//! CSV export of a settlement: no I/O, no dependency, nothing to quote.

use core::fmt::Write as _;

use super::{Settlement, kwh3};

/// How a CSV is written.
///
/// Every field is library-generated (an RFC 3339 instant, a number or an ASCII binding
/// key), so no field needs quoting and none can start a spreadsheet formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields, rename_all = "snake_case"))]
pub enum Dialect {
    /// Comma separator, decimal point, English headers.
    #[default]
    English,
    /// Semicolon separator, decimal comma, German headers: what German Excel opens
    /// without an import dialog.
    German,
}

impl Dialect {
    const fn separator(self) -> char {
        match self {
            Self::English => ',',
            Self::German => ';',
        }
    }

    const fn headers(self) -> [&'static str; 6] {
        match self {
            Self::English => {
                ["quarter_hour", "binding", "bound_kw", "limit_kw", "cut_kwh", "lost_energy_kwh"]
            }
            Self::German => {
                ["Viertelstunde", "Bindender Term", "Wert kW", "P_lim kW", "Kappung kWh", "Ausfallarbeit kWh"]
            }
        }
    }

    fn number(self, value: String) -> String {
        match self {
            Self::English => value,
            Self::German => value.replace('.', ","),
        }
    }
}

impl Settlement {
    /// The settlement as CSV: a header line, then one line per quarter hour with its start
    /// (RFC 3339, Berlin offset), the binding term's key, its value in kW, the limit in kW,
    /// the cut of the grid location's connection cap in kWh (0 unless capped,
    /// [`settle_location`](super::settle_location)) and the lost energy in kWh, both with 3
    /// decimals. Lines end in CRLF (RFC 4180).
    ///
    /// ```
    /// # use bilarem::settlement::{Dialect, Plant, Row};
    /// # use bilarem::{Direction, Measure, Method, settle, limit::Limit};
    /// # use rust_decimal_macros::dec;
    /// # let measure = Measure::new("2026-07-14T10:00+02:00".parse()?, "2026-07-14T10:15+02:00".parse()?, Direction::Negative)?;
    /// # let rows = [
    /// #     Row::new("2026-07-14T09:45+02:00".parse()?).actual(dec!(500)),
    /// #     Row::new("2026-07-14T10:00+02:00".parse()?).limit(Limit::ReferenceProfile { instructed_kw: dec!(300) }),
    /// # ];
    /// let s = settle(&measure, &Plant::non_fluctuating(dec!(1000)), Method::FlatRate, &rows)?;
    /// assert_eq!(
    ///     s.to_csv(Dialect::German),
    ///     "Viertelstunde;Bindender Term;Wert kW;P_lim kW;Kappung kWh;Ausfallarbeit kWh\r\n\
    ///      2026-07-14T10:00:00+02:00;last_unrestricted;500;300;0,000;50,000\r\n",
    /// );
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn to_csv(&self, dialect: Dialect) -> String {
        let sep = dialect.separator();
        let mut out = dialect.headers().join(&sep.to_string());
        out.push_str("\r\n");
        for q in &self.quarters {
            let r = &q.result;
            // Writing to a String cannot fail.
            let _ = q.quarter.write_berlin(&mut out, 'T', true);
            let _ = write!(
                out,
                "{sep}{}{sep}{}{sep}{}{sep}{}{sep}{}\r\n",
                r.binding().key(),
                dialect.number(r.bound_kw().normalize().to_string()),
                dialect.number(r.limit_kw().normalize().to_string()),
                dialect.number(kwh3(q.cut_kwh)),
                dialect.number(kwh3(q.rounded_kwh())),
            );
        }
        out
    }
}
