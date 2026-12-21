+++
title = "Regulatory basis"
description = "The sources behind bilarem: BNetzA decisions BK6-23-241 (BilAReM) of 7 May 2026 and BK8-26-001-A of 10 December 2026, their dates, scope and structure, and the documents they refer to."
weight = 43
[extra]
group = "Reference"
+++

## The decision

**BK6-23-241**, the Bundesnetzagentur's ruling chamber 6 decision of **7 May 2026** on the
balancing and lost-energy rules for redispatch (*Bilanzierungs- und
Ausfallarbeitsregelungen für den Redispatch*, BilAReM). It replaces the earlier rules of
BK6-20-059, -060 and -061.

| From | What applies |
|---|---|
| 1 July 2026 | chapter 3: lost energy; measures before are settled under the earlier rules |
| 1 October 2026 | the annex to BilAReM (the balancing-related process rules moved out of MaBiS) |
| 31 December 2028 | end of the flat-rate method for wind and solar |
| 1 January 2031 | target: SRs relevant to the transmission grid in the planned-value model |
| 31 December 2031 | end of the waiver of grid-operator balancing in the forecast model |

## BK8-26-001-A

Ruling chamber 8's decision of **10 December 2026** on the reimbursement of balancing the
grid operator does not do, in the forecast model of distribution grids. It takes effect
on **1 January 2027** (Tz. 6) and ends on **31 December 2031**. bilarem takes from it:

| Tz. | Rule | Guide |
|---|---|---|
| 2.2–2.4, 2.6 | the reimbursement: mixed price of 72.5 % ID-AEP and 27.5 % reBAP plus 1.35 €/MWh, signed | [Balancing](@/docs/balancing.md) |
| 2.5 | a market adjustment counts from the quarter hour after its report; an unavailability always | [Settlement](@/docs/settlement.md) |

Its cost recognition for the grid operator (Tz. 3) and publication duty (Tz. 4) are the
grid operator's regulatory accounts, not part of the settlement.

## Scope

BilAReM applies to plants of **100 kW** and more (§ 13a para. 1 EnWG), aggregated as
§ 9 para. 3 EEG 2023 prescribes, and to plants of any size the grid operator can control.
It does not apply to the 16.7 Hz railway grid. **Fluctuating** plants are onshore wind,
offshore wind and solar (§ 3 nos. 48, 49, 41 EEG 2023); every other plant is
non-fluctuating. Which plants are in scope is the caller's decision; bilarem's
`PlantKind` distinguishes the four kinds the rules need.

## Structure

| Chapter | Subject | Guide |
|---|---|---|
| 1 | Definitions | [Lost energy](@/docs/lost-energy.md) |
| 2 | Balancing: models, financial correction, migration | [Balancing](@/docs/balancing.md) |
| 3 | Lost energy: limit, methods, wind, Wind-Bin, solar, non-fluctuating, overbuild | [Methods](@/docs/methods.md), [Wind](@/docs/wind.md), [Solar](@/docs/solar.md) |
| 4, 5 | Data exchange and processes | not computed by bilarem |
| 6 | Information and reconciliation deadlines | [Deadlines](@/docs/deadlines.md) |

## Documents referred to

- **EEG 2023**, Anlage 2 Nr. 5: the certified power curve of a wind turbine.
- **FGW TR 6**, Anhang C: the power curve where none is certified.
- **IEC 61400-12-1**: the 0.5 m/s wind-speed bins.
- **BK6-24-174**: the market-communication rules defining a working day.
- **MSCONS** (EDI@Energy): the metering series carrying lost energy, at most 3 decimals of
  kWh.

The decisions are published by the Bundesnetzagentur. Quotes on this site are from
BK6-23-241 of 7 May 2026 and BK8-26-001-A of 10 December 2026. Nothing here is legal
advice.
