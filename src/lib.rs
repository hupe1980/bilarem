#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]

mod error;
mod num;
mod result;
mod rule_set;
mod time;

pub mod balancing;
pub mod calendar;
pub mod deadlines;
pub mod dispatchable;
pub mod glossary;
pub mod input;
pub mod limit;
pub mod method;
pub mod overbuild;
pub mod settlement;
pub mod solar;
pub mod split;
pub mod wind;

pub use error::{Chapter, Error, Rejections, Result};
pub use method::Method;
pub use num::round_kwh;
pub use result::{Binding, QuarterResult, Term};
pub use rule_set::RuleSet;
pub use settlement::{Case, Location, Plant, Row, Settlement, compare, settle, settle_location};
pub use time::{Direction, Measure, PlantKind, QuarterHour, Restriction};

/// The site's examples compile and pass: every Rust block of `site/content` is a doctest.
#[cfg(doctest)]
mod site {
    macro_rules! pages {
        ($($name:ident => $path:literal),* $(,)?) => {
            $( #[doc = include_str!(concat!("../site/content/", $path))] struct $name; )*
        };
    }
    pages! {
        Home => "_index.md",
        GettingStarted => "docs/getting-started.md",
        Settlement => "docs/settlement.md",
        Data => "docs/data.md",
        Reconciliation => "docs/reconciliation.md",
        Time => "docs/time.md",
        LostEnergy => "docs/lost-energy.md",
        ResultsAndErrors => "docs/results-and-errors.md",
        Methods => "docs/methods.md",
        Wind => "docs/wind.md",
        WindBin => "docs/wind-bin.md",
        Solar => "docs/solar.md",
        NonFluctuating => "docs/non-fluctuating.md",
        OverbuildAndSplit => "docs/overbuild-and-split.md",
        Balancing => "docs/balancing.md",
        Deadlines => "docs/deadlines.md",
    }
}
