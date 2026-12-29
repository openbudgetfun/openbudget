//! Ports of `tax_export_csv_test.dart`, `tax_export_token_test.dart` and
//! `tax_export_download_test.dart`.

use std::collections::BTreeMap;
use std::collections::HashMap;

use axum::http::StatusCode;
use axum::http::header;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_db::Id;
use serde_json::json;

use super::super::export::testing;
use super::Book;
use super::Spec;
use super::at;
use super::code;
use super::date;
use super::line;

// ---- CSV fields ----

#[test]
fn fields_quote_commas_quotes_and_line_breaks() {
	assert_eq!(testing::field("a,b"), "\"a,b\"");
	assert_eq!(testing::field("say \"hi\""), "\"say \"\"hi\"\"\"");
	assert_eq!(testing::field("two\nlines"), "\"two\nlines\"");
}

#[test]
fn fields_neutralise_text_a_spreadsheet_would_run_as_a_formula() {
	assert_eq!(
		testing::field("=HYPERLINK(\"x\")"),
		"\"'=HYPERLINK(\"\"x\"\")\""
	);
	assert_eq!(testing::field("+1 shop"), "'+1 shop");
	assert_eq!(testing::field("-cmd"), "'-cmd");
	assert_eq!(testing::field("@SUM(A1)"), "'@SUM(A1)");
	assert_eq!(testing::field("\tcmd"), "'\tcmd");
}

#[test]
fn fields_leave_plain_numbers_untouched_so_amounts_still_add_up() {
	assert_eq!(testing::field("-12.34"), "-12.34");
	assert_eq!(testing::field("-1200"), "-1200");
	assert_eq!(testing::field("42"), "42");
}

#[test]
fn amounts_are_exact_decimal_strings_at_the_currency_exponent() {
	assert_eq!(testing::decimal(-120000, 2), "-1200.00");
	assert_eq!(testing::decimal(5, 2), "0.05");
	assert_eq!(testing::decimal(-5, 3), "-0.005");
	assert_eq!(testing::decimal(123456, 0), "123456");
	assert_eq!(testing::decimal(i64::MIN, 2), "-92233720368547758.08");
}

// ---- Tokens ----

fn expiry() -> DateTime<Utc> {
	at(2026, 11, 13) + Duration::hours(12) + Duration::minutes(10)
}

fn tamper(token: &str, index: usize, mask: u8) -> String {
	let (body, signature) = token.split_once('.').unwrap();
	let mut bytes = URL_SAFE_NO_PAD.decode(body).unwrap();
	bytes[index] ^= mask;
	format!("{}.{signature}", URL_SAFE_NO_PAD.encode(bytes))
}

#[tokio::test]
async fn a_minted_token_verifies_to_the_same_payload_until_its_inclusive_expiry() {
	let book = Book::new().await;
	let token = testing::mint(&book.state, book.user, book.entity.id, 2026, expiry());
	assert_eq!(
		testing::verify(&book.state, &token, expiry() - Duration::minutes(1)),
		Some((book.entity.id, 2026))
	);
	assert!(
		testing::verify(&book.state, &token, expiry()).is_some(),
		"the expiry is inclusive"
	);
	assert!(testing::verify(&book.state, &token, expiry() + Duration::milliseconds(1)).is_none());
}

#[tokio::test]
async fn a_token_signed_with_another_key_is_rejected() {
	let book = Book::new().await;
	let other = Book::new().await;
	let token = testing::mint(&other.state, book.user, book.entity.id, 2026, expiry());
	let other_key_state = crate::api::state::BackendState::new_with_providers(
		openbudget_db::open_in_memory().await.unwrap(),
		"https://app.openbudget.test",
		b"another-signing-key",
		None,
		|_| None,
	)
	.unwrap();
	assert!(testing::verify(&other_key_state, &token, expiry()).is_none());
	// The same server key under a different purpose never yields this key.
	assert!(testing::verify(&book.state, &token, expiry()).is_some());
}

#[tokio::test]
async fn a_tampered_user_entity_year_or_expiry_is_rejected() {
	let book = Book::new().await;
	let token = testing::mint(&book.state, book.user, book.entity.id, 2026, expiry());
	for (index, mask) in [(0, 0xff), (16, 0xff), (32, 0x01), (43, 0x01)] {
		let forged = tamper(&token, index, mask);
		assert!(
			testing::verify(&book.state, &forged, expiry()).is_none(),
			"byte {index}"
		);
	}
}

#[tokio::test]
async fn malformed_tokens_are_rejected_without_panicking() {
	let book = Book::new().await;
	for token in ["", "abc", "a.b.c", "....", "x.y", "$$$.###", "....zip"] {
		assert!(
			testing::verify(&book.state, token, expiry()).is_none(),
			"{token:?}"
		);
		let response = testing::download(&book.state, &book.env, token).await;
		assert_eq!(response.status(), StatusCode::NOT_FOUND, "{token:?}");
	}
}

#[tokio::test]
async fn the_token_carries_nothing_but_ids_a_year_and_an_expiry() {
	let book = Book::new().await;
	let token = testing::mint(&book.state, book.user, book.entity.id, 2026, expiry());
	let parts = token.split('.').collect::<Vec<_>>();
	assert_eq!(parts.len(), 2);
	assert!(
		token
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
	);
	assert_eq!(URL_SAFE_NO_PAD.decode(parts[0]).unwrap().len(), 44);
	assert!(!token.contains('@'));
}

// ---- Downloads ----

/// A minimal RFC 4180 reader for the archive's own CSV.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
	let mut rows = vec![];
	let mut row = vec![];
	let mut field = String::new();
	let mut quoted = false;
	let mut chars = text.chars().peekable();
	while let Some(c) = chars.next() {
		if quoted {
			match c {
				'"' if chars.peek() == Some(&'"') => {
					field.push('"');
					chars.next();
				}
				'"' => quoted = false,
				_ => field.push(c),
			}
			continue;
		}
		match c {
			'"' => quoted = true,
			',' => row.push(std::mem::take(&mut field)),
			'\r' => {}
			'\n' => {
				row.push(std::mem::take(&mut field));
				rows.push(std::mem::take(&mut row));
			}
			_ => field.push(c),
		}
	}
	if !field.is_empty() || !row.is_empty() {
		row.push(field);
		rows.push(row);
	}
	rows
}

struct Export {
	filename: String,
	summary: Vec<Vec<String>>,
	lines: Vec<Vec<String>>,
	readme: String,
}

impl Export {
	fn header(&self) -> HashMap<String, String> {
		self.summary
			.iter()
			.skip(1)
			.filter(|row| row[0] == "header")
			.map(|row| (row[1].clone(), row[6].clone()))
			.collect()
	}

	fn amount(&self, section: &str, item: &str, label: &str, code: &str) -> String {
		self.summary
			.iter()
			.find(|row| {
				row[0] == section
					&& (item.is_empty() || row[1] == item)
					&& (label.is_empty() || row[3] == label)
					&& (code.is_empty() || row[2] == code)
			})
			.unwrap_or_else(|| panic!("no {section} {item} {label} {code}"))[4]
			.clone()
	}
}

async fn download(book: &Book, token: &str) -> Option<Export> {
	let response = testing::download(&book.state, &book.env, token).await;
	if response.status() == StatusCode::NOT_FOUND {
		return None;
	}
	assert_eq!(response.status(), StatusCode::OK);
	let headers = response.headers().clone();
	assert_eq!(headers[header::CONTENT_TYPE], "application/zip");
	assert_eq!(headers[header::CACHE_CONTROL], "no-store");
	let disposition = headers[header::CONTENT_DISPOSITION]
		.to_str()
		.unwrap()
		.to_owned();
	let filename = disposition
		.strip_prefix("attachment; filename=\"")
		.and_then(|s| s.strip_suffix('"'))
		.unwrap()
		.to_owned();
	let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap();
	let files: BTreeMap<String, String> = testing::unzip(&bytes).into_iter().collect();
	assert_eq!(
		files.keys().cloned().collect::<Vec<_>>(),
		["README.txt", "lines.csv", "summary.csv"]
	);
	Some(Export {
		filename,
		summary: parse_csv(&files["summary.csv"]),
		lines: parse_csv(&files["lines.csv"]),
		readme: files["README.txt"].clone(),
	})
}

fn token_from(url: &str) -> String {
	let last = url.rsplit('/').next().unwrap();
	last.strip_suffix(".zip").unwrap().to_owned()
}

async fn link(book: &Book, entity: &openbudget_db::Entity, start_year: Option<i32>) -> String {
	let mut args = json!({"entityId": entity.id.to_string()});
	if let Some(year) = start_year {
		args["startYear"] = json!(year);
	}
	book.call("createExportLink", args)
		.await
		.unwrap()
		.as_str()
		.unwrap()
		.to_owned()
}

/// The README and the summary's header facts of the book's own export, for
/// tests of what they say.
pub(super) async fn archive_text(book: &Book) -> String {
	let token = token_from(&link(book, &book.entity, None).await);
	let export = download(book, &token).await.unwrap();
	let mut text = export.readme.clone();
	for (item, value) in export.header() {
		text.push_str(&format!("\n{item}={value}"));
	}
	text
}

/// The earlier download fixture: a GB sole trader with VAT, FX and one
/// uncoded line, exporting at noon on 13 November 2026.
async fn trader() -> Book {
	let book = Book::with(Spec::kind(EntityKind::SoleTrader)).await;
	book.set_clock(at(2026, 11, 13) + Duration::hours(12));
	book.save_profile(&book.entity).await.unwrap();
	let gbp = book.named_account(&book.entity, "GBP", "GBP").await;
	let usd = book.named_account(&book.entity, "USD", "USD").await;
	book.rate(date(2026, 6, 14), "USD", "1").await;
	book.rate(date(2026, 6, 14), "GBP", "0.8").await;
	book.txn(
		&gbp,
		date(2026, 6, 10),
		"Website build invoice",
		120000,
		vec![
			line(120000)
				.code("universal.income.self_employment")
				.sales(20000),
		],
	)
	.await;
	book.txn(
		&usd,
		date(2026, 6, 15),
		"Software subscription",
		-120000,
		vec![
			line(-120000)
				.code("universal.expense.software")
				.business(60)
				.sales(-20000),
		],
	)
	.await;
	book.coded_on(&gbp, date(2026, 8, 1), -30000, "universal.expense.travel")
		.await;
	let (mut header, _) = book
		.txn(&gbp, date(2026, 5, 6), "Uncoded till receipt", 9999, vec![])
		.await;
	header.description = "Uncoded till receipt".into();
	header.save(&book.state.db).await.unwrap();
	book
}

#[tokio::test]
async fn the_link_url_carries_no_personal_data() {
	let book = trader().await;
	let url = link(&book, &book.entity, Some(2026)).await;
	let path = url.strip_prefix("https://app.openbudget.test").unwrap();
	assert!(path.starts_with("/tax/export/"));
	assert!(path.ends_with(".zip"));
	assert!(!path.contains('@'));
	assert!(!path.contains("Test book"));
	assert!(!path.contains('?'));
	let token = token_from(&url);
	assert_eq!(token.split('.').count(), 2);
	assert!(
		token
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
	);
}

#[tokio::test]
async fn the_download_is_a_zip_whose_lines_sum_to_the_summary_totals() {
	let book = trader().await;
	let url = link(&book, &book.entity, Some(2026)).await;
	let export = download(&book, &token_from(&url)).await.unwrap();
	assert_eq!(export.filename, "openbudget-tax-2026.zip");
	let header = export.header();
	assert_eq!(header["summary currency"], "GBP");
	assert_eq!(header["tax year"], "2026/27");
	assert_eq!(header["rules layer"], "rule pack");
	assert!(!header["rules version"].is_empty());
	assert_eq!(header["uncategorised lines"], "1");
	assert_eq!(
		export.amount("income totals", "", "", "gb.se.turnover"),
		"1000.00"
	);
	assert_eq!(
		export.amount("expense totals", "", "", "gb.se.phone_office"),
		"480.00"
	);
	assert_eq!(
		export.amount("expense totals", "", "", "gb.se.car_van_travel"),
		"300.00"
	);
	assert_eq!(
		export.amount("sales tax", "total", "collected", ""),
		"200.00"
	);
	assert_eq!(export.amount("sales tax", "total", "paid", ""), "96.00");

	let lines = export.lines.iter().skip(1).collect::<Vec<_>>();
	assert_eq!(lines.len(), 4);
	// Sum in minor units: the CSV amounts are exact two-decimal strings.
	let minor = |s: &str| -> i64 { s.replace('.', "").parse().unwrap() };
	let mut sums: BTreeMap<String, i64> = BTreeMap::new();
	for row in &lines {
		if !row[9].is_empty() {
			*sums.entry(row[9].clone()).or_default() += minor(&row[5]);
		}
	}
	let totals: BTreeMap<String, i64> = export
		.summary
		.iter()
		.skip(1)
		.filter(|row| row[0].ends_with("totals") && !row[2].is_empty())
		.map(|row| (row[2].clone(), minor(&row[4])))
		.collect();
	assert_eq!(sums, totals);

	let fx = lines.iter().find(|row| row[4] == "USD").unwrap();
	assert_eq!(fx[0], "2026-06-15");
	assert_eq!(fx[1], "");
	assert_eq!(fx[2], "Software subscription");
	assert_eq!(fx[3], "-1200.00");
	assert_eq!(fx[5], "480.00");
	assert_eq!(fx[6], "0.8");
	assert_eq!(fx[7], "2026-06-14");
	assert_eq!(fx[8], "market");
	assert_eq!(fx[9], "gb.se.phone_office");
	assert!(!fx[10].is_empty());
	assert_eq!(fx[11], "60");
	assert_eq!(fx[12], "160.00");
	let uncoded = lines
		.iter()
		.find(|row| row[2] == "Uncoded till receipt")
		.unwrap();
	assert_eq!(uncoded[3], "99.99");
	assert_eq!(uncoded[5], "");
	assert_eq!(uncoded[9], "");

	let rules = openbudget_core::tax::rules::pack_for(TaxJurisdiction::Gb)
		.rule_set(2026)
		.unwrap();
	assert!(
		export
			.readme
			.contains(&rules.version_for(TaxJurisdiction::Gb))
	);
	assert!(export.readme.replace('\n', " ").contains("not tax advice"));
}

#[tokio::test]
async fn amounts_are_decimal_strings_at_the_currency_exponent() {
	let book = trader().await;
	let url = link(&book, &book.entity, Some(2026)).await;
	let export = download(&book, &token_from(&url)).await.unwrap();
	let train = export
		.lines
		.iter()
		.skip(1)
		.find(|row| row[4] == "GBP" && row[3] == "-300.00")
		.unwrap();
	assert_eq!(train[5], "300.00");
	assert_eq!(train[3].split('.').next_back().unwrap().len(), 2);
	assert_eq!(export.amount("income totals", "", "", ""), "1000.00");
}

async fn japan() -> Book {
	let book = Book::with(Spec {
		currency: "JPY",
		country: "JP",
		time_zone: "Asia/Tokyo",
		year_end: (12, 31),
		..Spec::default()
	})
	.await;
	book.set_clock(at(2026, 11, 13) + Duration::hours(12));
	let account = book.account(&book.entity, "JPY").await;
	book.coded_on(
		&account,
		date(2026, 3, 15),
		123456,
		"universal.income.other",
	)
	.await;
	book
}

#[tokio::test]
async fn a_zero_decimal_currency_carries_no_decimal_places() {
	let book = japan().await;
	let url = link(&book, &book.entity, Some(2026)).await;
	let export = download(&book, &token_from(&url)).await.unwrap();
	let rows = export.lines.iter().skip(1).collect::<Vec<_>>();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0][4], "JPY");
	assert_eq!(rows[0][3], "123456");
	assert_eq!(rows[0][5], "123456");
	assert_eq!(export.amount("income totals", "", "", ""), "123456");
}

#[tokio::test]
async fn a_link_without_a_year_resolves_the_entity_tax_year() {
	let book = japan().await;
	let url = link(&book, &book.entity, None).await;
	let export = download(&book, &token_from(&url)).await.unwrap();
	assert_eq!(export.filename, "openbudget-tax-2026.zip");
	let header = export.header();
	assert_eq!(header["tax year"], "2026");
	assert_eq!(header["rules layer"], "universal");
}

#[tokio::test]
async fn ten_minutes_later_the_download_refuses() {
	let book = trader().await;
	let now = at(2026, 11, 13) + Duration::hours(12);
	let url = link(&book, &book.entity, Some(2026)).await;
	let token = token_from(&url);
	assert!(download(&book, &token).await.is_some());
	book.set_clock(now + Duration::minutes(10));
	assert!(
		download(&book, &token).await.is_some(),
		"the expiry is inclusive"
	);
	book.set_clock(now + Duration::minutes(10) + Duration::milliseconds(1));
	assert!(download(&book, &token).await.is_none());
}

#[tokio::test]
async fn a_tampered_year_fails() {
	let book = trader().await;
	let token = token_from(&link(&book, &book.entity, Some(2026)).await);
	assert!(download(&book, &tamper(&token, 32, 0x01)).await.is_none());
}

#[tokio::test]
async fn another_users_token_for_the_same_entity_fails() {
	let book = trader().await;
	let (stranger, _) = book.stranger(Spec::default()).await;
	let token = testing::mint(&book.state, stranger, book.entity.id, 2026, expiry());
	assert!(download(&book, &token).await.is_none());
}

#[tokio::test]
async fn a_token_for_an_entity_the_user_no_longer_owns_fails() {
	let book = trader().await;
	let (stranger, _) = book.stranger(Spec::default()).await;
	let token = testing::mint(&book.state, book.user, book.entity.id, 2026, expiry());
	assert!(download(&book, &token).await.is_some());
	book.edit(&book.entity, |e| e.owner_id = stranger).await;
	assert!(download(&book, &token).await.is_none());
}

/// The earlier server's download re-checked only the signature, the expiry
/// and that the entity still has the owner minted into the token; it never
/// re-checked the member who asked for the link. A member removed inside the
/// link's ten minutes can therefore still use it, exactly as before. This
/// pins that behaviour so a change to it is deliberate.
#[tokio::test]
async fn a_link_a_removed_member_minted_still_downloads_until_it_expires() {
	let book = trader().await;
	let (accountant, _) = book.stranger(Spec::default()).await;
	let member = openbudget_db::NewEntityMember {
		entity_id: book.entity.id,
		user_id: accountant,
		role: "accountant".into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let url = book
		.call_as(
			accountant,
			"createExportLink",
			json!({"entityId": book.entity.id.to_string(), "startYear": 2026}),
		)
		.await
		.unwrap();
	let token = url.as_str().unwrap().rsplit('/').next().unwrap().to_owned();
	member.destroy(&book.state.db).await.unwrap();
	book.state.invalidate_entity(book.entity.id);
	assert_eq!(
		code(
			book.call_as(
				accountant,
				"createExportLink",
				json!({"entityId": book.entity.id.to_string(), "startYear": 2026}),
			)
			.await
		),
		"ForbiddenException"
	);
	assert!(download(&book, &token).await.is_some());
}

#[tokio::test]
async fn a_token_for_a_missing_entity_fails() {
	let book = trader().await;
	let token = testing::mint(
		&book.state,
		book.user,
		Id::from_uuid(uuid::Uuid::new_v4()),
		2026,
		expiry(),
	);
	assert!(download(&book, &token).await.is_none());
}

#[tokio::test]
async fn a_link_cannot_be_created_for_a_foreign_entity() {
	let book = trader().await;
	let (_, theirs) = book.stranger(Spec::default()).await;
	let result = book
		.call(
			"createExportLink",
			json!({"entityId": theirs.id.to_string()}),
		)
		.await;
	assert_eq!(code(result), "ForbiddenException");
}

#[tokio::test]
async fn path_traversal_and_foreign_suffixes_are_plain_not_found() {
	let book = trader().await;
	let token = token_from(&link(&book, &book.entity, Some(2026)).await);
	for probe in [
		"../../etc/passwd".to_owned(),
		format!("{token}/../x.zip"),
		format!("{token}.zip.zip"),
		format!("{token}%2e%2e"),
	] {
		let response = testing::download(&book.state, &book.env, &probe).await;
		assert_eq!(response.status(), StatusCode::NOT_FOUND, "{probe}");
		let body = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(&body[..], b"Not found");
	}
}

#[tokio::test]
async fn formula_text_in_a_description_is_neutralised_in_the_export() {
	let book = trader().await;
	let gbp = book.named_account(&book.entity, "Injected", "GBP").await;
	book.txn(
		&gbp,
		date(2026, 9, 1),
		"=HYPERLINK(\"https://evil.test\",\"x\")",
		-1000,
		vec![line(-1000).code("universal.expense.travel")],
	)
	.await;
	let token = token_from(&link(&book, &book.entity, Some(2026)).await);
	let export = download(&book, &token).await.unwrap();
	let row = export
		.lines
		.iter()
		.find(|row| row[2].contains("HYPERLINK"))
		.unwrap();
	assert!(row[2].starts_with('\''));
}

#[tokio::test]
async fn the_public_route_serves_the_zip_without_a_session() {
	let book = trader().await;
	// The route uses the wall clock: mint a token that is valid now.
	let token = testing::mint(
		&book.state,
		book.user,
		book.entity.id,
		2026,
		Utc::now() + Duration::minutes(5),
	);
	let app = crate::api::router::<()>(book.state.clone());
	let request = axum::http::Request::get(format!("/tax/export/{token}.zip"))
		.body(axum::body::Body::empty())
		.unwrap();
	let response = super::on_big_stack(async move {
		use tower::ServiceExt;
		app.oneshot(request).await.unwrap()
	})
	.await;
	assert_eq!(response.status(), StatusCode::OK);
	assert_eq!(response.headers()[header::CONTENT_TYPE], "application/zip");
	let app = crate::api::router::<()>(book.state.clone());
	let request = axum::http::Request::get("/tax/export/not-a-token.zip")
		.body(axum::body::Body::empty())
		.unwrap();
	let response = super::on_big_stack(async move {
		use tower::ServiceExt;
		app.oneshot(request).await.unwrap()
	})
	.await;
	assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
