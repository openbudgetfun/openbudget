//! German filing and payment deadlines for one calendar year. Only the
//! annual returns roll forward under §108 Abs. 3 AO; prepayment and
//! Voranmeldung dates are shown as the statute states them.

use chrono::NaiveDate;

use super::tables::de_advisor_filing_deadline;
use super::tables::de_filing_deadline;
use crate::tax::model::EntityKind;
use crate::tax::model::TaxDeadline;
use crate::tax::model::TaxDeadlineKind;
use crate::tax::model::TaxDeadlineKind::Filing;
use crate::tax::model::TaxDeadlineKind::FilingAndPayment;
use crate::tax::model::TaxDeadlineKind::Payment;
use crate::tax::model::TaxEvidenceGrade::Primary;
use crate::tax::model::TaxYear;
use crate::tax::model::utc_date;
use crate::tax::model::ymd;
use crate::tax::pack::sort_tax_deadlines;
use crate::tax::profile::DeEinkunftsArt;
use crate::tax::profile::DeTaxProfile;

const AO_149: &str = "https://www.gesetze-im-internet.de/ao_1977/__149.html";
const EGAO: &str = "https://www.gesetze-im-internet.de/aoeg_1977/art_97__36.html";
const ESTG_37: &str = "https://www.gesetze-im-internet.de/estg/__37.html";
const GEWSTG_19: &str = "https://www.gesetze-im-internet.de/gewstg/__19.html";
const USTG_18: &str = "https://www.gesetze-im-internet.de/ustg_1980/__18.html";
const LST_ANMELDUNG: &str = "https://www.bundesfinanzministerium.de/Content/DE/Downloads/BMF_Schreiben/Steuerarten/Lohnsteuer/2025-08-14-Muster-Lohnsteuer-Anmeldung-2026.pdf?__blob=publicationFile&v=6";

const QUARTERS: [(i32, &str); 4] = [
	(3, "1. Quartal"),
	(6, "2. Quartal"),
	(9, "3. Quartal"),
	(12, "4. Quartal"),
];

struct D<'a> {
	period: &'a TaxYear,
	id: &'static str,
	title: String,
	kind: TaxDeadlineKind,
	due: NaiveDate,
	source: &'static str,
	citation: &'static str,
	note: &'static str,
	depends_on_profile: bool,
	span: Option<(NaiveDate, NaiveDate, String)>,
	rolled_from: Option<NaiveDate>,
}

impl D<'_> {
	fn build(self) -> TaxDeadline {
		let (start, end, label) = self.span.unwrap_or_else(|| {
			(
				self.period.start,
				self.period.end,
				self.period.label.clone(),
			)
		});
		TaxDeadline {
			id: self.id.to_string(),
			title: self.title,
			kind: self.kind,
			due_date: self.due,
			period_start: start,
			period_end: end,
			period_label: label,
			source: self.source.to_string(),
			citation: self.citation.to_string(),
			grade: Primary,
			depends_on_profile: self.depends_on_profile,
			note: Some(self.note.to_string()),
			rolled_from: self.rolled_from,
		}
	}
}

pub fn de_deadlines(period: &TaxYear, profile: &DeTaxProfile) -> Vec<TaxDeadline> {
	let year = period.start_year;
	let next = year + 1;
	let kind = profile.common.entity_kind;
	let returns = match kind {
		EntityKind::Individual => "Einkommensteuererklärung",
		EntityKind::SoleTrader => "Einkommensteuer-, Gewerbesteuer- und Umsatzsteuererklärung",
		EntityKind::Company => "Körperschaftsteuer-, Gewerbesteuer- und Umsatzsteuererklärung",
	};
	let d = |id, title: String, kind, due, source, citation, note| D {
		period,
		id,
		title,
		kind,
		due,
		source,
		citation,
		note,
		depends_on_profile: false,
		span: None,
		rolled_from: None,
	};
	let mut all = Vec::new();

	let nominal_self = ymd(next, 7, 31);
	let own = de_filing_deadline(year);
	all.push(D {
		rolled_from: (own != nominal_self).then_some(nominal_self),
		..d(
			"de.erklaerung.abgabe",
			format!("Abgabe der {returns}"),
			Filing,
			own,
			AO_149,
			"§ 149 Abs. 2 AO: sieben Monate nach Ablauf des Kalenderjahres; § 108 Abs. 3 AO",
			"Gilt ohne Steuerberater oder Lohnsteuerhilfeverein. Wer nicht zur Abgabe verpflichtet ist, hat eigene Fristen.",
		)
	});

	let advised = de_advisor_filing_deadline(year);
	let nominal_advised = utc_date(year + 2, 3, 0);
	let transition = year <= 2024;
	all.push(D {
		rolled_from: (!transition && advised != nominal_advised).then_some(nominal_advised),
		..d(
			"de.erklaerung.abgabe-beraten",
			format!("Abgabe der {returns} mit Steuerberater"),
			Filing,
			advised,
			if transition { EGAO } else { AO_149 },
			if transition {
				"Art. 97 § 36 Abs. 3 EGAO: Übergangsfrist; § 108 Abs. 3 AO"
			} else {
				"§ 149 Abs. 3 AO: Ende Februar des zweiten Folgejahres; § 108 Abs. 3 AO"
			},
			"Gilt, wenn ein Steuerberater oder Lohnsteuerhilfeverein die Erklärung erstellt.",
		)
	});

	if kind != EntityKind::Company {
		for (month, ordinal) in [(3, "Erste"), (6, "Zweite"), (9, "Dritte"), (12, "Vierte")] {
			all.push(d(
				"de.est.vorauszahlung",
				format!("{ordinal} Einkommensteuer-Vorauszahlung"),
				Payment,
				ymd(year, month, 10),
				ESTG_37,
				"§ 37 EStG: 10. März, 10. Juni, 10. September und 10. Dezember",
				"Gilt, wenn das Finanzamt Vorauszahlungen festgesetzt hat; das geschieht ab 400 € im Jahr und 100 € je Termin.",
			));
		}
	}

	let trade_tax = kind == EntityKind::Company
		|| (kind == EntityKind::SoleTrader && profile.einkunfts_art == DeEinkunftsArt::Gewerblich);
	if trade_tax {
		for (month, ordinal) in [(2, "Erste"), (5, "Zweite"), (8, "Dritte"), (11, "Vierte")] {
			all.push(D {
				depends_on_profile: kind == EntityKind::SoleTrader,
				..d(
					"de.gewst.vorauszahlung",
					format!("{ordinal} Gewerbesteuer-Vorauszahlung"),
					Payment,
					ymd(year, month, 15),
					GEWSTG_19,
					"§ 19 GewStG: 15. Februar, 15. Mai, 15. August und 15. November",
					"Gilt, wenn die Gemeinde Vorauszahlungen festgesetzt hat; der Mindestbetrag je Termin ist 50 €.",
				)
			});
		}
	}

	let quarter_span = |end_month: i32, label: &str| {
		(
			utc_date(year, end_month - 2, 1),
			utc_date(year, end_month + 1, 1),
			format!("{label} {year}"),
		)
	};
	if kind != EntityKind::Individual
		&& profile.common.sales_tax_registered
		&& !profile.small_business_exemption
	{
		for (end_month, label) in QUARTERS {
			all.push(D {
				depends_on_profile: true,
				span: Some(quarter_span(end_month, label)),
				..d(
					"de.ust.voranmeldung",
					"Umsatzsteuer-Voranmeldung und -Zahlung".to_string(),
					FilingAndPayment,
					utc_date(year, end_month + 1, 10),
					USTG_18,
					"§ 18 UStG: der 10. Tag nach Ablauf des Zeitraums",
					"Geht vom Quartal aus; bei über 9.000 € Vorjahressteuer gilt der Monat. Mit Dauerfristverlängerung verschiebt sich der Termin um einen Monat.",
				)
			});
		}
	}
	if kind == EntityKind::Company {
		for (end_month, label) in QUARTERS {
			all.push(D {
				span: Some(quarter_span(end_month, label)),
				..d(
					"de.lohnsteuer.anmeldung",
					"Lohnsteuer-Anmeldung und -Zahlung".to_string(),
					FilingAndPayment,
					utc_date(year, end_month + 1, 10),
					LST_ANMELDUNG,
					"BMF Muster Lohnsteuer-Anmeldung 2026: der 10. Tag nach Ablauf des Zeitraums",
					"Gilt, wenn die Firma Lohn zahlt. Der Zeitraum richtet sich nach der Vorjahressteuer: Monat über 5.000 €, Quartal über 1.080 €, sonst Jahr; hier steht das Quartal.",
				)
			});
		}
	}
	sort_tax_deadlines(all.into_iter().map(D::build).collect())
}
