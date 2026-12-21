//! The earlier server's receipt, inbox and document tests, run through the
//! real routes: the RPC endpoints, the signed blob routes and the books
//! module. Each test runs on its own current-thread runtime, so the
//! thread-local reader and fault hooks below belong to that test alone.

use std::io::Cursor;

use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use image::ImageEncoder;
use image::Rgb;
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use openbudget_db::Connection;
use openbudget_db::NewPayee;
use openbudget_db::NewTransaction;
use tower::ServiceExt;

use super::*;

mod documents;
mod endpoint;
mod extractor;
mod images;
mod reading;
mod tenancy;

#[cfg(feature = "history-rehearsal")]
mod postgres;

/// Named points where a test stops a keep or attach, standing in for a
/// process stop or a storage failure.
pub(crate) mod faults {
	use std::cell::RefCell;

	use super::super::Error;
	use super::super::Outcome;

	thread_local! {
		static ARMED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
		static HIT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
	}

	/// Fails the next pass through `point`, once.
	pub(crate) fn arm(point: &'static str) {
		ARMED.with_borrow_mut(|armed| armed.push(point));
	}

	pub(crate) fn hits() -> Vec<String> {
		HIT.with_borrow(Clone::clone)
	}

	pub(crate) fn hit(point: &str) -> Outcome<()> {
		let fire = ARMED.with_borrow_mut(|armed| {
			let found = armed.iter().position(|p| *p == point);
			found.map(|i| armed.remove(i)).is_some()
		});
		if fire {
			HIT.with_borrow_mut(|hit| hit.push(point.to_owned()));
			return Err(Error::internal("simulated interruption"));
		}
		Ok(())
	}
}

/// Runs one test on a 16 MiB thread with its own runtime: unoptimised builds
/// keep every dispatcher arm in one future.
pub(super) fn run<F, Fut>(body: F)
where
	F: FnOnce() -> Fut + Send,
	Fut: std::future::Future<Output = ()>,
{
	std::thread::scope(|scope| {
		std::thread::Builder::new()
			.stack_size(16 * 1024 * 1024)
			.spawn_scoped(scope, || {
				tokio::runtime::Builder::new_current_thread()
					.enable_all()
					.build()
					.unwrap()
					.block_on(body());
			})
			.unwrap()
			.join()
			.unwrap();
	});
}

/// A signed-in person.
#[derive(Clone)]
pub(super) struct Who {
	pub user: User,
	pub token: String,
}

/// A refused call: the error's code and message.
#[derive(Debug)]
pub(super) struct Refused {
	pub status: StatusCode,
	pub code: String,
	pub message: String,
}

pub(super) const BAD: &str = "ValidationException";
pub(super) const GONE: &str = "NotFoundException";
pub(super) const DENIED: &str = "ForbiddenException";
pub(super) const ANONYMOUS: &str = "AuthenticationRequiredException";

/// One server with a business book in ledger mode and a personal budget,
/// both owned by `me`.
#[derive(Clone)]
pub(super) struct T {
	pub state: BackendState,
	pub api: Router,
	pub me: Who,
	pub book: Id<Entity>,
	pub personal: Id<Entity>,
	pub expense: String,
	pub checking: String,
}

/// The binary answer of a blob route.
pub(super) struct Binary {
	pub status: StatusCode,
	pub bytes: Vec<u8>,
	pub content_type: Option<String>,
	pub content_disposition: Option<String>,
}

impl T {
	pub async fn new() -> Self {
		Self::in_db(openbudget_db::open_in_memory().await.unwrap()).await
	}

	pub async fn in_db(db: openbudget_db::Db) -> Self {
		let state = BackendState::new(db, "https://example.org", b"synthetic-receipts-test-key", None).unwrap();
		let api: Router = crate::api::router(state.clone());
		let me = person(&state, "owner").await;
		let mut t = Self {
			state,
			api,
			me: me.clone(),
			book: Id::from_uuid(Uuid::nil()),
			personal: Id::from_uuid(Uuid::nil()),
			expense: String::new(),
			checking: String::new(),
		};
		t.book = t.budget(&me, "Business book", "company").await;
		(t.expense, t.checking) = t.chart(&me, t.book).await;
		t.personal = t.budget(&me, "Personal budget", "individual").await;
		t
	}

	pub fn db(&self) -> &openbudget_db::Db {
		&self.state.db
	}

	/// A budget made through the entity route, as a person makes one.
	pub async fn budget(&self, who: &Who, name: &str, kind: &str) -> Id<Entity> {
		let made = self
			.ok(who, "entity/create", json!({"name":name,"kind":kind,"countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London"}))
			.await;
		id(&made, "id").unwrap()
	}

	/// An expense account and the bank account of a company's starter chart.
	pub async fn chart(&self, who: &Who, book: Id<Entity>) -> (String, String) {
		let chart = self.ok(who, "ledger/listAccounts", json!({"entityId":book})).await;
		let find = |hit: &dyn Fn(&Value) -> bool| {
			str_id(&chart.as_array().unwrap().iter().find(|a| hit(a)).unwrap()["id"])
		};
		(find(&|a| a["type"] == "expense"), find(&|a| a["code"] == "1000"))
	}

	pub async fn stranger(&self, name: &str) -> Who {
		person(&self.state, name).await
	}

	pub async fn call(&self, who: Option<&Who>, path: &str, args: Value) -> Result<Value, Refused> {
		let mut request = Request::post(format!("/{path}")).header(header::CONTENT_TYPE, "application/json");
		if let Some(who) = who {
			request = request.header(header::AUTHORIZATION, format!("Bearer {}", who.token));
		}
		let response = self
			.api
			.clone()
			.oneshot(request.body(Body::from(args.to_string())).unwrap())
			.await
			.unwrap();
		let status = response.status();
		let data = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		let value: Value = serde_json::from_slice(&data).unwrap_or_default();
		if status == StatusCode::OK {
			return Ok(value);
		}
		Err(Refused {
			status,
			code: value["code"].as_str().unwrap_or_default().to_owned(),
			message: value["message"].as_str().unwrap_or_default().to_owned(),
		})
	}

	pub async fn ok(&self, who: &Who, path: &str, args: Value) -> Value {
		self.call(Some(who), path, args)
			.await
			.unwrap_or_else(|e| panic!("{path}: {} {}", e.code, e.message))
	}

	/// Asserts `path` is refused with `code` and returns the refusal.
	pub async fn refused(&self, who: Option<&Who>, path: &str, args: Value, code: &str) -> Refused {
		match self.call(who, path, args).await {
			Ok(value) => panic!("{path} was accepted: {value}"),
			Err(e) => {
				assert_eq!(e.code, code, "{path}: {}", e.message);
				e
			}
		}
	}

	/// Sends `bytes` to, or reads from, one signed URL.
	pub async fn binary(&self, url: &str, bytes: Option<&[u8]>) -> Binary {
		let path = &url[url.find("/api/").unwrap()..];
		let request = match bytes {
			Some(bytes) => Request::post(path)
				.header(header::CONTENT_TYPE, "application/octet-stream")
				.body(Body::from(bytes.to_vec())),
			None => Request::get(path).body(Body::empty()),
		};
		let response = self.api.clone().oneshot(request.unwrap()).await.unwrap();
		let status = response.status();
		let (content_type, content_disposition) = {
			let header = |name| {
				response
					.headers()
					.get(name)
					.map(|v: &HeaderValue| v.to_str().unwrap().to_owned())
			};
			(header(header::CONTENT_TYPE), header(header::CONTENT_DISPOSITION))
		};
		let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec();
		Binary {
			status,
			bytes,
			content_type,
			content_disposition,
		}
	}

	/// Begins a stage for `bytes` and uploads them.
	pub async fn stage(&self, entity: Id<Entity>, inbox: bool, bytes: &[u8], mime: &str, name: &str) -> Value {
		let method = if inbox { "beginInboxUpload" } else { "beginUpload" };
		let upload = self
			.ok(&self.me, &format!("receipt/{method}"), json!({"entityId":entity,"fileName":name,"mimeType":mime,"sizeBytes":bytes.len()}))
			.await;
		let sent = self.binary(&upload_url(&upload), Some(bytes)).await;
		assert_eq!(sent.status, StatusCode::OK, "{}", String::from_utf8_lossy(&sent.bytes));
		upload
	}

	pub async fn row(&self, rid: &Value) -> Option<ReceiptAttachment> {
		let rid: Id<ReceiptAttachment> = Id::from_uuid(rid.as_str().unwrap().parse().unwrap());
		ReceiptAttachment::query()
			.filter(|r| r.id.eq(rid))
			.first(self.db())
			.await
			.unwrap()
	}

	pub async fn exists(&self, path: &str) -> bool {
		storage::blob(self.db(), path).await.unwrap().is_some()
	}

	pub async fn journals(&self) -> Vec<Value> {
		self.ok(&self.me, "ledger/listJournals", json!({"entityId":self.book}))
			.await
			.as_array()
			.unwrap()
			.clone()
	}

	pub fn lines(&self, amount: i64) -> Value {
		json!([
			{"ledgerAccountId":self.expense,"currencyCode":"GBP","debitMinor":amount,"creditMinor":0,"baseDebitMinor":amount,"baseCreditMinor":0,"fxRate":"1","fxRateSource":"identity"},
			{"ledgerAccountId":self.checking,"currencyCode":"GBP","debitMinor":0,"creditMinor":amount,"baseDebitMinor":0,"baseCreditMinor":amount,"fxRate":"1","fxRateSource":"identity"},
		])
	}

	/// A posted journal in the business book.
	pub async fn post(&self, amount: i64) -> Value {
		let draft = self
			.ok(&self.me, "ledger/saveDraftJournal", json!({"entityId":self.book,"date":DATE,"source":"manual","lines":self.lines(amount)}))
			.await;
		self.ok(&self.me, "ledger/postJournal", json!({"entityId":self.book,"journalId":draft["id"]}))
			.await
	}

	pub async fn account(&self, entity: Id<Entity>, name: &str, currency: &str) -> Account {
		NewAccount {
			entity_id: entity,
			name: name.into(),
			kind: "checking".into(),
			currency_code: currency.into(),
			balance_source: "transactions".into(),
			balance_minor: 0,
			on_budget: true,
			institution_id: None,
			plaid_connection_id: None,
			plaid_account_id: None,
			reported_balance_minor: None,
			reported_balance_at: None,
			ledger_account_id: None,
			reconciled_through_date: None,
			note: None,
			sort_order: 0,
			closed_at: None,
		}
		.insert(self.db())
		.await
		.unwrap()
	}

	/// A spending transaction of `minor` on `account`.
	pub async fn spend(&self, account: &Account, minor: i64, date: Day, description: &str, payee: Option<&str>) -> Transaction {
		let payee_id = match payee {
			Some(name) => Some(
				NewPayee {
					entity_id: account.entity_id,
					name: name.into(),
				}
				.insert(self.db())
				.await
				.unwrap()
				.id,
			),
			None => None,
		};
		NewTransaction {
			entity_id: account.entity_id,
			account_id: account.id,
			date,
			amount_minor: -minor,
			base_amount_minor: -minor,
			fx_rate: "1".into(),
			fx_rate_date: date,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "uncleared".into(),
			flag: None,
			payee_id,
			description: description.into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(self.db())
		.await
		.unwrap()
	}
}

pub(super) const DATE: &str = "2026-11-29";

async fn person(state: &BackendState, name: &str) -> Who {
	let registered = crate::api::auth::register_email_password(
		state,
		&format!("{name}-{}@receipts.openbudget.test", Uuid::new_v4().simple()),
		"Example-password-ForTests-47!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	Who {
		user: Id::from_uuid(registered.auth_user_id.parse().unwrap()),
		token: registered.token,
	}
}

pub(super) fn upload_url(upload: &Value) -> String {
	let described: Value = serde_json::from_str(upload["uploadDescription"].as_str().unwrap()).unwrap();
	assert_eq!(described["type"], "binary");
	described["url"].as_str().unwrap().to_owned()
}

/// The storage path a signed URL names.
pub(super) fn url_path(url: &str) -> String {
	let query = &url[url.find('?').unwrap() + 1..];
	let path = query
		.split('&')
		.find_map(|pair| pair.strip_prefix("path="))
		.unwrap();
	path.replace("%2F", "/")
}

pub(super) fn sha256(bytes: &[u8]) -> String {
	BackendState::sha256_hex(bytes)
}

/// A deterministic generator for camera-like noise.
pub(super) struct Noise(u32);

impl Noise {
	pub fn new() -> Self {
		Self(1)
	}

	pub fn next(&mut self) -> u32 {
		self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
		self.0
	}
}

/// A white receipt with a dark printed band where its text would be.
pub(super) fn receipt_image() -> RgbImage {
	let mut image = RgbImage::from_pixel(500, 400, Rgb([255, 255, 255]));
	for y in 50..98 {
		for x in 20..470 {
			if (x / 14 + y / 12) % 3 != 0 {
				image.put_pixel(x, y, Rgb([0, 0, 0]));
			}
		}
	}
	image
}

/// Black Helvetica lines on a white `width` by `height` picture, drawn by
/// the real `pdftoppm` (this server has no font rasterizer of its own):
/// `size` points high, `leading` apart, the first baseline at (`left`,
/// `baseline`) from the top-left corner.
pub(super) fn printed(
	tools: &super::ocr::Tools,
	lines: &[&str],
	(width, height): (u32, u32),
	(left, baseline): (u32, u32),
	size: u32,
	leading: u32,
) -> RgbImage {
	let mut commands = format!("BT /F1 {size} Tf {left} {} Td {leading} TL ", height - baseline);
	for line in lines {
		commands.push_str(&format!("({line}) Tj T* "));
	}
	commands.push_str("ET");
	let page = pdf(&[
		b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
		b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_vec(),
		format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>").into_bytes(),
		b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
		stream("", commands.as_bytes()),
	]);
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("picture.pdf");
	std::fs::write(&file, page).unwrap();
	let output = std::process::Command::new(&tools.pdftoppm)
		.args(["-png", "-r", "72", "-singlefile"])
		.arg(&file)
		.output()
		.unwrap();
	assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
	image::load_from_memory(&output.stdout).unwrap().to_rgb8()
}

/// The earlier `_receiptImage`: "Total: GBP 24.00" on a 500 by 400 picture.
pub(super) fn printed_receipt(tools: &super::ocr::Tools) -> RgbImage {
	printed(tools, &["Total: GBP 24.00"], (500, 400), (20, 90), 44, 0)
}

pub(super) fn jpeg(image: &RgbImage, quality: u8) -> Vec<u8> {
	let mut out = Vec::new();
	JpegEncoder::new_with_quality(&mut out, quality)
		.write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8)
		.unwrap();
	out
}

pub(super) fn png(image: &RgbImage) -> Vec<u8> {
	let mut out = Vec::new();
	PngEncoder::new(Cursor::new(&mut out))
		.write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8)
		.unwrap();
	out
}

/// Pastes `top` onto `image` at (`x`, `y`), scaled to `width`.
pub(super) fn paste(image: &mut RgbImage, top: &RgbImage, width: u32, x: u32, y: u32) {
	let height = top.height() * width / top.width();
	let top = image::imageops::resize(top, width, height, image::imageops::FilterType::Triangle);
	image::imageops::replace(image, &top, i64::from(x), i64::from(y));
}

/// Camera noise around `base` of the given amplitude mask, as the earlier
/// tests made it.
pub(super) fn noisy(width: u32, height: u32, mask: u32, half: i32) -> RgbImage {
	let mut noise = Noise::new();
	RgbImage::from_fn(width, height, |_, _| {
		let state = noise.next();
		let channel = |shift: u32, base: i32| (base + ((state >> shift) & mask) as i32 - half).clamp(0, 255) as u8;
		Rgb([channel(24, 160), channel(16, 150), channel(8, 140)])
	})
}

/// A photo above the 2 MB shrink threshold.
pub(super) fn retriable_photo() -> Vec<u8> {
	let mut image = noisy(2400, 1800, 49, 24);
	paste(&mut image, &receipt_image(), 1400, 100, 100);
	jpeg(&image, 96)
}

/// A 12-megapixel photo in the 5 to 8 MB range ordinary phones produce.
pub(super) fn large_phone_photo() -> Vec<u8> {
	large_phone_photo_of(&receipt_image())
}

pub(super) fn large_phone_photo_of(receipt: &RgbImage) -> Vec<u8> {
	let mut image = noisy(3024, 4032, 25, 12);
	paste(&mut image, receipt, 2000, 120, 240);
	jpeg(&image, 92)
}

/// A wide, noisy PNG too large to keep as a PNG duplicate.
pub(super) fn large_png_photo() -> Vec<u8> {
	png(&noisy(3000, 2000, 9, 4))
}

/// A PDF of the given objects, numbered from 1, with a classic xref table.
pub(super) fn pdf(objects: &[Vec<u8>]) -> Vec<u8> {
	let mut out = b"%PDF-1.4\n".to_vec();
	let mut positions = Vec::new();
	for (index, object) in objects.iter().enumerate() {
		positions.push(out.len());
		out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
		out.extend_from_slice(object);
		out.extend_from_slice(b"\nendobj\n");
	}
	let offset = out.len();
	out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
	for position in positions {
		out.extend_from_slice(format!("{position:010} 00000 n \n").as_bytes());
	}
	out.extend_from_slice(
		format!(
			"trailer\n<< /Root 1 0 R /Size {} >>\nstartxref\n{offset}\n%%EOF\n",
			objects.len() + 1
		)
		.as_bytes(),
	);
	out
}

pub(super) fn stream(dictionary: &str, body: &[u8]) -> Vec<u8> {
	let mut out = format!("<< {dictionary} /Length {} >>\nstream\n", body.len()).into_bytes();
	out.extend_from_slice(body);
	out.extend_from_slice(b"\nendstream");
	out
}

/// One page of PDF text lines.
pub(super) fn text_pdf(lines: &[&str]) -> Vec<u8> {
	let shown: Vec<_> = lines.iter().map(|line| format!("({line}) Tj T*")).collect();
	let text = format!("BT /F1 26 Tf 45 550 Td 36 TL {} ET", shown.join(" "));
	pdf(&[
		b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
		b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_vec(),
		b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 600] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
		b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
		stream("", text.as_bytes()),
	])
}

/// A one-page PDF whose page is a JPEG.
pub(super) fn scanned_pdf_of(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
	pdf(&[
		b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
		b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_vec(),
		b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 500 400] /Resources << /XObject << /Scan 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
		stream(
			&format!("/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode"),
			jpeg,
		),
		stream("", b"q 500 0 0 400 0 0 cm /Scan Do Q"),
	])
}

pub(super) fn scanned_pdf() -> Vec<u8> {
	scanned_pdf_of(&jpeg(&receipt_image(), 75), 500, 400)
}

/// Replaces the reader for this test's thread.
pub(super) fn read_as(
	reader: impl Fn(&[u8], &str, &str) -> Result<extract::Extraction, extract::ExtractionError> + 'static,
) {
	extract::tests_hook::set(Some(std::rc::Rc::new(reader)));
}

pub(super) fn day(y: i32, m: u32, d: u32) -> Day {
	NaiveDate::from_ymd_opt(y, m, d)
		.unwrap()
		.and_time(chrono::NaiveTime::MIN)
		.and_utc()
}

pub(super) fn str_id(v: &Value) -> String {
	v.as_str().unwrap().to_owned()
}
