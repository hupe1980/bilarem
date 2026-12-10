+++
title = "Readings"
description = "Where the BilAReM text allows more than one reading, which one bilarem takes and why; and the errors in the text."
weight = 40
[extra]
group = "Reference"
+++

A regulation written in prose leaves room an implementation cannot. This page lists every
place where bilarem had to decide, so that two parties using different software can see
where they might differ, and why bilarem reads the text as it does.

## Readings you choose

| Question | Readings | In bilarem |
|---|---|---|
| The theoretical output of a quarter hour from several wind-speed samples (3.2.2.1) | the curve at the mean speed, or the mean of the curve | `wind::Averaging`, no default |
| The twelve-month mean of a wind bin (3.2.3.2) | the mean of the monthly factors, or one factor from all value pairs | `Factors::twelve_month_mean`, or `Factors::from_stats` over the twelve months |
| Two elections for the same day that name different methods (3.2.1) | the text ranks neither above the other | refused; pass the one that counts |

## Readings bilarem takes

| Question | bilarem's reading | Why |
|---|---|---|
| Which month is "the following month" (3.2.2.1, 3.2.4.1)? | the month after the Berlin month in which the measure **starts** | the measure is placed by its start; the other reading (its end) differs only for measures across a month end |
| May the comparison window or day lie in the previous month? | **yes** | the text excludes only the following month, and its reason (values corrected until the 4th working day of that month) does not apply to the previous one |
| In which time zone is a day or a month? | Europe/Berlin, from the instant | the market's periods are German legal time |
| Comparison-day thresholds | quarter hours **≥ 10 %** count in the means; a day qualifies with one **> 10 %** | the text says "mindestens" in the first sentence and "mehr als" in the second |
| The comparison day after the measure | stepped over dark days like the day before | the text describes stepping back only; the rule is symmetric |
| `P_zertLK` of a bin (3.2.3.2) | the certified curve at the bin's **mean speed** | the text compares the bin's mean value pair with the curve; the bin centre differs by at most 0.25 m/s of slope |
| Order of `KF × P_theo` | one quotient, multiplied first | `KF` is its own symbol only for readability, as the decision's reasoning says |
| Rounding | none in the rules; `round_kwh` to 3 decimals of kWh, half away from zero, at the edge | the text names no precision; the metering series carry 3 decimals |
| Working day | the market-communication definition (BK6-24-174) | BilAReM does not define it; the Redispatch 2.0 process documents quote that definition |
| Flat-rate end after metering starts (3.2.1) | three months from the first metered day (§§ 187, 188 BGB), then the next 31 December | "mit einer Frist von drei Monaten zum Ablauf des nächsten 31.12." |
| Do ramp quarter hours have lost energy? | **yes**, those the measure caused (`Measure::with_ramps`) | chapter 2's balancing period includes "durch die Redispatch-Maßnahme verursachte Rampen", and 2.1.3 needs lost energy "für jede Viertelstunde des Ausgleichszeitraums"; the reasons (p. 26) limit it to ramps the measure caused, which the formula's clamp already handles |
| Market adjustments and unavailabilities reported after the measure began | **not applied**; the energy stays lost energy | BK8-26-001-A draft, 2.5: counted only "sofern sie vor Beginn der Redispatch-Maßnahme an den Netzbetreiber gemeldet wurden"; Rahmendokument 6.1.5: late data "werden … grundsätzlich nicht herangezogen". BilAReM sets no deadline; both sources are drafts |
| When does the measure begin, for that cut-off? | the first **instructed** quarter hour, not the first ramp quarter hour | the drafts speak of the measure, which the instruction defines; ramps follow from it |
| The cut-off in the planned-value model | the same | the BK8 draft covers the forecast model only; no document names another deadline |

## Errors in the text

- 3.2.1 refers to the solar flat-rate method as "Kapitel 3.2.3.3 (Solaranlagen)"; it is
  **3.2.4.3** (3.2.3 is offshore wind).
- 3.2.2.3 gives `P_0` "in kWh"; it is a power in **kW**, as the same definition in 3.3.2
  says.
