use super::*;
use axum::extract::Path;
use image::ImageFormat;
use image::ImageReader;
use image::Limits;
use lopdf::Document;
use lopdf::Object;
use lopdf::Stream;
use lopdf::content::Content;
use lopdf::content::Operation;
use lopdf::dictionary;
use openbudget_money::format_minor_for_code as money;
use std::io::Cursor;

// Store only the random lookup key. A URL also needs a signature scoped to
// the kind of document. Rotating the signing key invalidates existing links.
fn url(state: &BackendState, path: &str, key: &str, suffix: &str) -> String {
	let signature = state.sign_capability(&format!("invoice|{path}|{key}"));
	format!(
		"{}/invoices/{path}{key}.{signature}{suffix}",
		state.public_origin.trim_end_matches('/')
	)
}
pub(super) fn pdf_url(state: &BackendState, i: &Invoice) -> Option<String> {
	Some(url(state, "", i.public_token.as_deref()?, ".pdf"))
}
pub(super) fn logo_url(state: &BackendState, p: &InvoiceProfile) -> Option<String> {
	Some(url(state, "logo/", p.logo_token.as_deref()?, ""))
}
fn decode(data: &[u8]) -> Outcome<(image::DynamicImage, &'static str)> {
	let bad = || Error::validation("A logo must be a PNG or JPEG.");
	if data.is_empty() || data.len() > 1024 * 1024 {
		return Err(Error::validation("A logo must be at most 1 MB."));
	}
	let fmt = image::guess_format(data).map_err(|_| bad())?;
	let mime = match fmt {
		ImageFormat::Png => "image/png",
		ImageFormat::Jpeg => "image/jpeg",
		_ => return Err(bad()),
	};
	let mut reader = ImageReader::with_format(Cursor::new(data), fmt);
	let mut limits = Limits::default();
	limits.max_image_width = Some(4096);
	limits.max_image_height = Some(4096);
	limits.max_alloc = Some(64 * 1024 * 1024);
	reader.limits(limits);
	Ok((reader.decode().map_err(|_| bad())?, mime))
}
pub(super) async fn logo(tx: &Tx, p: &mut InvoiceProfile, m: &str, v: &Value) -> Outcome<()> {
	p.logo_token = None;
	p.logo_path = None;
	p.logo_mime_type = None;
	if m == "setLogo" {
		let raw = BASE64
			.decode(v["bytes"].as_str().unwrap_or_default())
			.map_err(|_| Error::validation("Invalid logo."))?;
		let (_, mime) = decode(&raw)?;
		let path = format!("invoice-logos/{}/{}", p.entity_id, Uuid::new_v4());
		NewObjectBlob {
			storage_path: path.clone(),
			content_type: mime.into(),
			sha256: BackendState::sha256_hex(&raw),
			bytes: raw,
			expires_at: None,
		}
		.insert(tx)
		.await?;
		p.logo_token = Some(Uuid::new_v4().simple().to_string());
		p.logo_path = Some(path);
		p.logo_mime_type = Some(mime.into());
	}
	Ok(())
}
fn lookup(state: &BackendState, path: &str, token: &str) -> Outcome<String> {
	let (key, sig) = token.split_once('.').ok_or_else(missing)?;
	if key.len() != 32
		|| !key.bytes().all(|c| c.is_ascii_hexdigit())
		|| sig.len() != 43
		|| !state.verify_capability(&format!("invoice|{path}|{key}"), sig)
	{
		return Err(missing());
	}
	Ok(key.to_owned())
}
fn missing() -> ApiError {
	Error::not_found("Not found")
}
async fn blob(state: &BackendState, path: String) -> Outcome<ObjectBlob> {
	let b = ObjectBlob::query()
		.filter(|b| b.storage_path.eq(path))
		.first(&state.db)
		.await?
		.ok_or_else(missing)?;
	if BackendState::sha256_hex(&b.bytes) != b.sha256 {
		return Err(missing());
	}
	Ok(b)
}
pub(crate) async fn pdf(
	State(state): State<BackendState>,
	Path(file): Path<String>,
) -> Outcome<Response> {
	let key = lookup(&state, "", file.strip_suffix(".pdf").ok_or_else(missing)?)?;
	let i = Invoice::query()
		.filter(|i| i.public_token.eq(Some(key)))
		.first(&state.db)
		.await?
		.filter(|i| matches!(i.status.as_str(), "issued" | "voided"))
		.ok_or_else(missing)?;
	let name = i.number.as_deref().unwrap_or("invoice").replace(
		|c: char| !c.is_ascii_alphanumeric() && !"._-".contains(c),
		"-",
	);
	let path = i
		.pdf_path
		.filter(|s| s.starts_with(&format!("invoices/{}/{}/", i.entity_id, i.id)))
		.ok_or_else(missing)?;
	let b = blob(&state, path).await?;
	if i.pdf_sha256.as_ref() != Some(&b.sha256) {
		return Err(missing());
	}
	let mut response = (
		[
			("content-type", "application/pdf"),
			("cache-control", "private, no-store"),
			("x-robots-tag", "noindex"),
			("referrer-policy", "no-referrer"),
			("x-content-type-options", "nosniff"),
		],
		b.bytes,
	)
		.into_response();
	response.headers_mut().insert(
		header::CONTENT_DISPOSITION,
		HeaderValue::from_str(&format!("inline; filename=\"{name}.pdf\""))
			.map_err(|_| missing())?,
	);
	Ok(response)
}
pub(crate) async fn image(
	State(state): State<BackendState>,
	Path(token): Path<String>,
) -> Outcome<Response> {
	let key = lookup(&state, "logo/", &token)?;
	let p = InvoiceProfile::query()
		.filter(|p| p.logo_token.eq(Some(key)))
		.first(&state.db)
		.await?
		.ok_or_else(missing)?;
	let path = p
		.logo_path
		.filter(|s| s.starts_with(&format!("invoice-logos/{}/", p.entity_id)))
		.ok_or_else(missing)?;
	let b = blob(&state, path).await?;
	if !matches!(b.content_type.as_str(), "image/png" | "image/jpeg") {
		return Err(missing());
	}
	Ok((
		[
			("content-type", b.content_type.as_str()),
			("cache-control", "public, max-age=86400"),
			("x-content-type-options", "nosniff"),
		],
		b.bytes,
	)
		.into_response())
}

fn calendar(d: Day) -> String {
	d.format("%-d %b %Y").to_string()
}
fn decimal(n: i64, scale: u8) -> String {
	let s = openbudget_money::format_minor_units(n, scale);
	s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
fn rate(n: i32) -> String {
	format!("{}%", decimal(n.into(), 2))
}
pub(super) fn message(
	state: &BackendState,
	i: &Invoice,
	p: &InvoiceProfile,
	today: Day,
	message: Option<String>,
) -> Outcome<InvoiceEmail> {
	let name = i
		.supplier_name
		.clone()
		.unwrap_or_else(|| p.trading_name.clone());
	let number = i.number.clone().unwrap_or_default();
	let amount_due = money(i.total_minor - i.paid_minor, &i.currency_code);
	let due_date = calendar(i.due_date);
	let late = i.due_date < today;
	let footer = [
		p.legal_name.clone(),
		p.company_number
			.as_ref()
			.map(|s| format!("Company number {s}")),
		i.supplier_tax_number
			.as_ref()
			.map(|s| format!("VAT number {s}")),
	]
	.into_iter()
	.flatten()
	.collect::<Vec<_>>()
	.join(" · ");
	let data = InvoiceEmail {
		kind_of_message: "invoice_email".into(),
		kind: InvoiceEmailKind::Invoice,
		to: i.customer_email.clone().unwrap_or_default(),
		reply_to: p.email.clone(),
		subject: format!("Invoice {number} from {name}"),
		preview: format!(
			"{amount_due} {}due on {due_date}.",
			if late { "was " } else { "" }
		),
		brand: Brand {
			name,
			accent: p.accent_color.clone(),
			logo_url: logo_url(state, p),
		},
		invoice: InvoiceSummary {
			number,
			customer_name: i.customer_name.clone().unwrap_or_default(),
			total: money(i.total_minor, &i.currency_code),
			amount_due,
			due_date,
			late,
			view_url: pdf_url(state, i)
				.ok_or_else(|| Error::validation("This invoice has no public PDF."))?,
		},
		message,
		payment_details: p.payment_details.clone(),
		footer: (!footer.is_empty()).then_some(footer),
	};
	data.validate()
		.map_err(|e| Error::validation(e.to_string()))?;
	Ok(data)
}

/// Issue and recipient edits are already committed. Record the attempt against
/// the exact PDF sent, even if the invoice changed while the provider responded.
pub(super) async fn deliver(state: &BackendState, i: &Invoice, data: InvoiceEmail) -> Outcome<()> {
	let mail = state
		.mail
		.as_ref()
		.ok_or_else(|| Error::validation("Invoice email is not configured."))?;
	let succeeded = mail.send_direct(&data).await.is_ok();
	let tx = begin_locked(state, i.entity_id).await?;
	lock(&tx, "invoice", i.id.uuid()).await?;
	let mut current = Invoice::query()
		.filter(|r| r.entity_id.eq(i.entity_id) & r.id.eq(i.id))
		.one(&tx)
		.await?;
	NewInvoiceDelivery {
		invoice_id: i.id,
		kind: "invoice".into(),
		to_email: Some(data.to),
		subject: Some(data.subject),
		succeeded,
		failure: (!succeeded).then(|| "Mail delivery failed.".into()),
		pdf_sha256: i.pdf_sha256.clone(),
	}
	.insert(&tx)
	.await?;
	if succeeded && current.first_sent_at.is_none() {
		current.first_sent_at = Some(stamp());
		current.save(&tx).await?;
	}
	tx.commit().await?;
	if !succeeded {
		return Err(Error::validation("The email could not be sent."));
	}
	Ok(())
}
pub(super) async fn freeze(
	tx: &Tx,
	i: &mut Invoice,
	p: &InvoiceProfile,
	rows: &[InvoiceLine],
	check: &Value,
) -> Outcome<()> {
	let logo = if let Some(path) = &p.logo_path {
		ObjectBlob::query()
			.filter(|b| b.storage_path.eq(path.clone()))
			.first(tx)
			.await?
			.map(|b| b.bytes)
	} else {
		None
	};
	let bytes = render(i, p, rows, check, logo)?;
	let sha = BackendState::sha256_hex(&bytes);
	let path = format!("invoices/{}/{}/{}.pdf", i.entity_id, i.id, sha);
	NewObjectBlob {
		storage_path: path.clone(),
		content_type: "application/pdf".into(),
		sha256: sha.clone(),
		bytes,
		expires_at: None,
	}
	.insert(tx)
	.await?;
	i.pdf_path = Some(path);
	i.pdf_sha256 = Some(sha);
	Ok(())
}

fn render(
	i: &Invoice,
	p: &InvoiceProfile,
	rows: &[InvoiceLine],
	check: &Value,
	logo: Option<Vec<u8>>,
) -> Outcome<Vec<u8>> {
	let amount = |n| money(n, &i.currency_code);
	let mut text = vec![];
	let mut push = |s: String| {
		for line in s.lines() {
			let chars = line.chars().collect::<Vec<_>>();
			for part in chars.chunks(60) {
				text.push(part.iter().collect::<String>());
			}
		}
	};
	push(
		i.supplier_name
			.clone()
			.unwrap_or_else(|| p.trading_name.clone()),
	);
	for s in [&i.supplier_address, &p.email, &p.phone, &p.website]
		.into_iter()
		.flatten()
	{
		push(s.clone())
	}
	push(format!(
		"Bill to   {}",
		i.customer_name.as_deref().unwrap_or_default()
	));
	if let Some(s) = &i.customer_address {
		push(s.clone())
	}
	if let Some(s) = &i.customer_tax_number {
		push(format!("Customer VAT number {s}"))
	}
	push(format!(
		"Issued {}     Due {}     {}",
		calendar(i.issue_date),
		calendar(i.due_date),
		i.currency_code
	));
	if let Some(day) = i.supply_date {
		push(format!("Tax point {}", calendar(day)))
	}
	if let Some(s) = &i.reference {
		push(format!("Reference {s}"))
	}
	push("Description     Quantity × unit price      Discount      Tax      Amount".into());
	for l in rows {
		push(l.description.clone());
		let tax = match l.tax_kind.as_str() {
			"standard" => rate(l.tax_rate_basis_points),
			"zeroRated" => "0%".into(),
			"exempt" => "Exempt".into(),
			"reverseCharge" => "Reverse charge".into(),
			_ => "No tax".into(),
		};
		push(format!(
			"   {} × {}     -{}     {}      {}",
			decimal(l.quantity_thousandths, 3),
			amount(l.unit_price_minor),
			rate(l.discount_basis_points),
			tax,
			amount(if i.tax_inclusive {
				l.gross_minor
			} else {
				l.net_minor
			})
		));
	}
	push(format!("Subtotal    {}", amount(i.subtotal_minor)));
	for r in invoice::summary(rows) {
		if r["taxKind"] == "standard" {
			push(format!(
				"Tax at {} on {}     {}",
				rate(r["rateBasisPoints"].as_i64().unwrap() as i32),
				amount(r["netMinor"].as_i64().unwrap()),
				amount(r["taxMinor"].as_i64().unwrap())
			));
		}
	}
	push(format!(
		"Total tax    {}          Total    {}",
		amount(i.tax_minor),
		amount(i.total_minor)
	));
	if let Some(n) = i.tax_in_tax_currency_minor {
		push(format!(
			"VAT in sterling {} at {} GBP per {} {}",
			money(n, "GBP"),
			i.tax_currency_rate.as_deref().unwrap_or_default(),
			i.currency_code,
			i.tax_currency_rate_date.map(calendar).unwrap_or_default()
		))
	}
	if let Some(notes) = check["notes"].as_array() {
		for n in notes {
			push(n.as_str().unwrap_or_default().into());
		}
	}
	if let Some(s) = &i.notes {
		push(s.clone())
	}
	if let Some(s) = &p.payment_details {
		push(format!(
			"How to pay\n{s}\nUse {} as payment reference.",
			i.number.as_deref().unwrap_or_default()
		))
	}
	if let Some(s) = &p.legal_name {
		push(s.clone())
	}
	if let Some(s) = &p.company_number {
		push(format!("Company number {s}"))
	}
	if let Some(s) = &i.supplier_tax_number {
		push(format!("VAT number {s}"))
	}
	if let Some(s) = &p.footer {
		push(s.clone())
	}
	let mut doc = Document::with_version("1.5");
	let pages = doc.new_object_id();
	let mut kids = vec![];
	let mut resources = lopdf::Dictionary::new();
	let mut logo_size = None;
	if let Some(bytes) = logo {
		let image = decode(&bytes)?.0.thumbnail(400, 160).to_rgba8();
		let (w, h) = image.dimensions();
		let rgb = image
			.pixels()
			.flat_map(|px| {
				let alpha = u32::from(px[3]);
				[px[0], px[1], px[2]]
					.map(|c| ((u32::from(c) * alpha + 255 * (255 - alpha)) / 255) as u8)
			})
			.collect();
		let image=doc.add_object(Stream::new(dictionary!{"Type"=>"XObject","Subtype"=>"Image","Width"=>w as i64,"Height"=>h as i64,"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8},rgb));
		resources.set("XObject", dictionary! {"Logo"=>image});
		logo_size = Some((w as i64 / 4, h as i64 / 4));
	}
	let bad = || Error::internal("Could not render invoice.");
	let font = include_bytes!("../../../../assets/fonts/SkribbleNoto-Regular.ttf");
	let face = ttf_parser::Face::parse(font, 0).map_err(|_| bad())?;
	let mut glyphs = std::collections::BTreeMap::new();
	let accent =
		u32::from_str_radix(p.accent_color.trim_start_matches('#'), 16).unwrap_or(0x0f766e);
	for (index, chunk) in text.chunks(44).enumerate() {
		let mut ops = vec![];
		let mut op = |name: &str, values| ops.push(Operation::new(name, values));
		if let Some((w, h)) = logo_size {
			op("q", vec![]);
			op(
				"cm",
				vec![
					w.into(),
					0.into(),
					0.into(),
					h.into(),
					450.into(),
					780.into(),
				],
			);
			op("Do", vec!["Logo".into()]);
			op("Q", vec![]);
		}
		op(
			"rg",
			[16, 8, 0]
				.into_iter()
				.map(|k| Object::Real(((accent >> k) & 255u32) as f32 / 255.0))
				.collect(),
		);
		op("re", vec![40.into(), 765.into(), 515.into(), 4.into()]);
		op("f", vec![]);
		let title = format!(
			"{}{} {}   ·   {}",
			if i.status == "voided" { "VOID  " } else { "" },
			if check["form"] == "plain" {
				"Invoice"
			} else {
				"VAT invoice"
			},
			i.number.as_deref().unwrap_or_default(),
			index + 1
		);
		for (n, line) in std::iter::once(&title).chain(chunk).enumerate() {
			if n == 1 {
				op("rg", vec![0.into(), 0.into(), 0.into()]);
			}
			let encoded = line
				.chars()
				.flat_map(|c| {
					let g = face.glyph_index(c).unwrap_or(ttf_parser::GlyphId(0));
					glyphs.insert(g.0, c);
					g.0.to_be_bytes()
				})
				.collect::<Vec<_>>();
			op("BT", vec![]);
			op(
				"Tf",
				vec!["F1".into(), (if n == 0 { 15 } else { 9 }).into()],
			);
			op(
				"Td",
				vec![
					40.into(),
					(if n == 0 { 792 } else { 760 - n as i64 * 16 }).into(),
				],
			);
			op(
				"Tj",
				vec![Object::String(encoded, lopdf::StringFormat::Hexadecimal)],
			);
			op("ET", vec![]);
		}
		let content = doc.add_object(Stream::new(
			dictionary! {},
			Content { operations: ops }.encode().map_err(|_| bad())?,
		));
		let page = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>pages,"Contents"=>content});
		kids.push(page.into());
	}
	// Embed the application's font and map each used glyph back to its Unicode text.
	let mut widths = vec![];
	let mut cmap = String::from(
		"/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n/CMapName /Invoice def /CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
	);
	for (g, c) in glyphs {
		let width = face.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0) as i64 * 1000
			/ i64::from(face.units_per_em());
		widths.push(Object::Integer(g.into()));
		widths.push(Object::Array(vec![width.into()]));
		let unicode = c
			.encode_utf16(&mut [0; 2])
			.iter()
			.map(|u| format!("{u:04X}"))
			.collect::<String>();
		cmap.push_str(&format!(
			"1 beginbfchar\n<{g:04X}> <{unicode}>\nendbfchar\n"
		));
	}
	cmap.push_str("endcmap CMapName currentdict /CMap defineresource pop end end");
	let unicode = doc.add_object(Stream::new(dictionary! {}, cmap.into_bytes()));
	let file = doc.add_object(Stream::new(
		dictionary! {"Length1"=>font.len() as i64},
		font.to_vec(),
	));
	let descriptor=doc.add_object(dictionary!{"Type"=>"FontDescriptor","FontName"=>"SkribbleNoto-Regular","Flags"=>4,"FontBBox"=>vec![(-1000).into(),(-500).into(),2000.into(),1500.into()],"ItalicAngle"=>0,"Ascent"=>1069,"Descent"=>-293,"CapHeight"=>714,"StemV"=>80,"FontFile2"=>file});
	let cid=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"CIDFontType2","BaseFont"=>"SkribbleNoto-Regular","CIDSystemInfo"=>dictionary!{"Registry"=>Object::string_literal("Adobe"),"Ordering"=>Object::string_literal("Identity"),"Supplement"=>0},"FontDescriptor"=>descriptor,"CIDToGIDMap"=>"Identity","W"=>widths});
	let f=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type0","BaseFont"=>"SkribbleNoto-Regular","Encoding"=>"Identity-H","DescendantFonts"=>vec![cid.into()],"ToUnicode"=>unicode});
	resources.set("Font", dictionary! {"F1"=>f});
	doc.objects.insert(pages,Object::Dictionary(dictionary!{"Type"=>"Pages","Count"=>kids.len() as i64,"Kids"=>kids,"Resources"=>resources,"MediaBox"=>vec![0.into(),0.into(),595.into(),842.into()]}));
	let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
	doc.trailer.set("Root", root);
	doc.compress();
	let mut out = vec![];
	doc.save_to(&mut out).map_err(|_| bad())?;
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn money_with_symbol_grouping_and_currency_exponents() {
		for (n, c, s) in [
			(144000, "GBP", "£1,440.00"),
			(-1250, "EUR", "-€12.50"),
			(120000, "JPY", "¥120,000"),
			(123456789, "NGN", "₦1,234,567.89"),
			(5, "USD", "$0.05"),
		] {
			assert_eq!(money(n, c), s);
		}
	}
	#[test]
	fn dates_and_rates() {
		assert_eq!(
			calendar(date(&json!({"d":"2026-12-06"}), "d").unwrap()),
			"6 Dec 2026"
		);
		assert_eq!(rate(2000), "20%");
		assert_eq!(rate(550), "5.5%");
	}
}
