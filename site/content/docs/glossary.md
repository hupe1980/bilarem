+++
title = "Glossary"
description = "BilAReM's German terms and symbols in English and in bilarem: Ausfallarbeit, Vergleichszeitraum, Anlagenfaktor, Wind-Bin, Planwertmodell and more."
weight = 42
[extra]
group = "Reference"
+++

German terms are search aliases in the [API documentation](https://docs.rs/bilarem):
searching for *Ausfallarbeit* finds `QuarterResult`.

## The setting

| German | English | Notes |
|---|---|---|
| Redispatch 2.0 | redispatch | grid operators change plants' output to relieve congestion; since October 2021 including plants from 100 kW |
| BilAReM | | *Bilanzierungs- und Ausfallarbeitsregelungen für den Redispatch*, BNetzA BK6-23-241 |
| Netzbetreiber (ANB, VNB, ÜNB) | grid operator (connecting, distribution, transmission) | |
| Anlagenbetreiber, Direktvermarkter | plant operator, direct marketer | |
| Bilanzkreisverantwortlicher (BKV) | balance-responsible party | |
| Technische Ressource (TR) | technical resource | a plant or unit; lost energy is computed per TR |
| Steuerbare Ressource (SR) | controllable resource | what the grid operator instructs; one or more TRs |
| Marktlokation, Netzlokation | market location, grid location | metering points of the market and of the grid connection |

## Quantities

| German | Symbol | bilarem |
|---|---|---|
| Ausfallarbeit | `W_A,i` | `QuarterResult::kwh` |
| Mehrarbeit | `W_A,i < 0` | lost energy under `Direction::Positive` |
| Redispatch-Maßnahme | | `Measure` |
| Viertelstunde | `i` | `QuarterHour` |
| Wert der Leistungslimitierung | `P_lim,i` | `limit::Limit` |
| Aufforderungsfall, Duldungsfall, Referenzprofilverfahren | | `Limit::{Request, Toleration, ReferenceProfile}` |
| tatsächlicher Leistungsmittelwert | `P_ist,i` | `actual_kw` |
| theoretischer Leistungsmittelwert | `P_theo,i` | `theoretical_kw` |
| Korrekturfaktor | `KF` | `wind::Correction` |
| Vergleichszeitraum | `P_VZ,ist`, `P_VZ,theo` | `wind::comparison_window` |
| Vergleichstag | `P_VZ,ist`, `G_VZ` | `solar::comparison_day` |
| zertifizierte Leistungskennlinie | `P_zertLK` | `wind::CertifiedCurve` |
| Leistungsfaktor, Verlustfaktor | `KF_LBin`, `KF_V` | `wind::bin::Factors`, `wind::bin::loss_factor` |
| Ersatzwerte für einen Bin (Vormonat, Folgemonat, Mittelwert zwölf Monate) | | `wind::bin::Sources` |
| Einstrahlleistung | `G_i` | `irradiance_kw_m2` |
| Wechselrichterleistung | `P_WR` | `inverter_kw` |
| Anlagenfaktor | `AF` | `solar::plant_factor` |
| marktbedingte Anpassung, Meldung vor Beginn der Viertelstunde | `P_mbA,i` | `market_kw`, `Row::market`, `settlement::Ignored` |
| beanspruchbare Leistung | `P_bean,i` | `available_kw`, `Row::available` |
| Ausgleichszeitraum, Rampe | | `Measure::with_ramps` |
| Nennleistung, installierte Leistung | `P_nenn`, `P_inst` | `rated_kw`, `installed_kw` |
| geplante Fahrweise | `P_plan,i` | `planned_kw` |
| letzte vollständig gemessene Viertelstunde | `P_0` | `wind::last_unrestricted` |
| uneingeschränkt einspeisen | | `restriction: None` |
| Überbauung, Anschlussleistung, Netzlokation | `P_anschl` | `overbuild::cap`, `settle_location` |
| Referenzertrag, Standortertrag | | `split::SplitKey` |
| finanzieller Korrekturbetrag | `Korr_fin,i` | `balancing::financial_correction` |
| Aufwendungsersatz (BK8-26-001-A) | | `balancing::reimbursement` |
| Mischpreis: ID-AEP, reBAP | | `balancing::Prices` |
| Overheadkosten-Pauschale | | `balancing::OVERHEAD_EUR_MWH` (1.35 €/MWh) |

## Methods and process

| German | bilarem |
|---|---|
| Abrechnungsvariante | `method::Method` |
| Spitzabrechnung | `Method::Exact` |
| vereinfachte Spitzabrechnung | `Method::Simplified` |
| Pauschal-Abrechnung | `Method::FlatRate` |
| Wind-Bin-Verfahren | `Method::WindBin` |
| Festlegung, initiale Zuordnung | `method::Election::{Annual, Initial}` |
| Planwertmodell, Prognosemodell | `balancing::BalancingModel::{PlannedValue, Forecast}` |
| Zuordnungsmitteilung | `balancing::AssignmentNotice` |
| Werktag | `calendar::WorkingDays`, `calendar::MaKo` |
| Wetterdaten, Ersatzwerte | `deadlines::weather_data` |
| Vorab-Information | `deadlines::FORECAST_PRE_INFORMATION` |
| Abrechnung einer Maßnahme | `settle`, `Settlement` |
| Abstimmung der Ausfallarbeit | `compare`, `deadlines::reconciliation_ends` |
| Clearinggrenze, Clearinggrund | `Comparison::clearing_threshold_reached` (100 kWh) |
