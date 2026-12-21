//! The vocabulary: BilAReM's German terms, their symbols, and where they live here.
//!
//! Every German term is also a search alias in these docs: type "Ausfallarbeit" or
//! "Vergleichszeitraum" into the search box.
//!
//! | BilAReM | Symbol | bilarem |
//! |---|---|---|
//! | Ausfallarbeit | `W_A,i` | [`QuarterResult::kwh`](crate::QuarterResult::kwh) |
//! | Mehrarbeit | `W_A,i < 0` | negative lost energy, [`Direction::Positive`](crate::Direction::Positive) |
//! | Redispatch-Maßnahme | | [`Measure`](crate::Measure) |
//! | Abrechnung einer Maßnahme | `Σ W_A,i` | [`settle`](crate::settle), [`Settlement`](crate::Settlement) |
//! | Viertelstunde | `i` | [`QuarterHour`](crate::QuarterHour) |
//! | Technische / Steuerbare Ressource (TR / SR) | | technical / controllable resource |
//! | Planwertmodell / Prognosemodell | | [`BalancingModel`](crate::balancing::BalancingModel) |
//! | Zuordnungsmitteilung | | [`AssignmentNotice`](crate::balancing::AssignmentNotice) |
//! | finanzieller Korrekturbetrag | `Korr_fin,i` | [`financial_correction`](crate::balancing::financial_correction) |
//! | Aufwendungsersatz (BK8-26-001-A) | | [`reimbursement`](crate::balancing::reimbursement) |
//! | Mischpreis: ID-AEP, reBAP | | [`Prices`](crate::balancing::Prices) |
//! | Overheadkosten-Pauschale | | [`OVERHEAD_EUR_MWH`](crate::balancing::OVERHEAD_EUR_MWH) |
//! | Abrechnungsvariante | | [`Method`](crate::method::Method) |
//! | Spitzabrechnung / vereinfachte Spitzabrechnung / Pauschal-Abrechnung | | `Method::{Exact, Simplified, FlatRate}` |
//! | Wind-Bin-Verfahren | `KF_Bin` | [`Method::WindBin`](crate::method::Method::WindBin), [`wind::bin`](crate::wind::bin) |
//! | Festlegung, initiale Zuordnung | | [`Election`](crate::method::Election) |
//! | Wert der Leistungslimitierung | `P_lim,i` | [`Limit`](crate::limit::Limit) |
//! | Aufforderungsfall / Duldungsfall / Referenzprofilverfahren | | `Limit::{Request, Toleration, ReferenceProfile}` |
//! | tatsächlicher Leistungsmittelwert | `P_ist,i` | `actual_kw` |
//! | theoretischer Leistungsmittelwert | `P_theo,i` | `theoretical_kw` |
//! | Korrekturfaktor | `KF` | [`wind::Correction`](crate::wind::Correction) |
//! | Vergleichszeitraum (Wind) | `P_VZ,ist`, `P_VZ,theo` | [`wind::comparison_window`](crate::wind::comparison_window) |
//! | Vergleichstag (PV) | `P_VZ,ist`, `G_VZ` | [`solar::comparison_day`](crate::solar::comparison_day) |
//! | zertifizierte Leistungskennlinie | `P_zertLK` | [`wind::CertifiedCurve`](crate::wind::CertifiedCurve) |
//! | Leistungsfaktor / Verlustfaktor | `KF_LBin` / `KF_V` | [`bin::Factors`](crate::wind::bin::Factors) / [`bin::loss_factor`](crate::wind::bin::loss_factor) |
//! | Ersatzwerte für einen Bin: Vormonat, Folgemonat, Mittelwert zwölf Monate | | [`bin::Sources`](crate::wind::bin::Sources) |
//! | marktbedingte Anpassung, Meldung vor Beginn der Viertelstunde | `P_mbA,i` | `market_kw`, [`Row::market`](crate::Row::market), [`Ignored`](crate::settlement::Ignored) |
//! | beanspruchbare Leistung / Nichtbeanspruchbarkeit | `P_bean,i` | `available_kw`, [`Row::available`](crate::Row::available) |
//! | Ausgleichszeitraum, Rampe | | [`Measure::with_ramps`](crate::Measure::with_ramps) |
//! | Wechselrichterleistung | `P_WR` | `inverter_kw` |
//! | Einstrahlleistung | `G_i` | `irradiance_kw_m2` |
//! | Anlagenfaktor | `AF` | [`solar::plant_factor`](crate::solar::plant_factor) |
//! | Nennleistung / installierte Leistung | `P_inst` | `rated_kw` / `installed_kw` |
//! | geplante Fahrweise, Ex-ante-Planungsdaten | `P_plan,i` | `planned_kw` |
//! | letzte vollständig gemessene Viertelstunde | `P_0` | [`wind::last_unrestricted`](crate::wind::last_unrestricted) |
//! | uneingeschränkt einspeisen | | `restriction: None`, [`Restriction`](crate::Restriction) |
//! | Überbauung, Anschlussleistung, Netzlokation | `P_anschl` | [`overbuild::cap`](crate::overbuild::cap), [`settle_location`](crate::settle_location) |
//! | Clearinggrenze, Clearinggrund | 100 kWh | [`Comparison::clearing_threshold_reached`](crate::settlement::Comparison::clearing_threshold_reached) |
//! | Referenzertrag / Standortertrag | | [`SplitKey`](crate::split::SplitKey) |
//! | Werktag | | [`calendar::WorkingDays`](crate::calendar::WorkingDays), [`calendar::MaKo`](crate::calendar::MaKo) |
//! | Wetterdaten, Ersatzwerte | | [`deadlines::weather_data`](crate::deadlines::weather_data) |
//! | Abstimmung der Ausfallarbeit | | [`compare`](crate::compare), [`deadlines::reconciliation_ends`](crate::deadlines::reconciliation_ends) |
//! | Vorab-Information | | [`deadlines::FORECAST_PRE_INFORMATION`](crate::deadlines::FORECAST_PRE_INFORMATION) |
//!
//! ## Errors in the text
//!
//! - 3.2.1 sends solar flat-rate to "Kapitel 3.2.3.3 (Solaranlagen)"; it is **3.2.4.3**.
//! - 3.2.2.3 gives `P_0` "in kWh"; it is a power, **kW** (3.3.2 says kW).
