use std::io::Cursor;
use std::io::Read;

use super::*;
const MAX: usize = 40 * 1024 * 1024;
const LARGE: &str = "An import takes at most 40 MB of files";
pub(super) async fn add(tx: &Tx, r: &mut DataImport, v: &Value) -> Outcome<()> {
	if r.status != "collecting" || r.source == "ynabApi" {
		return Err(Error::validation("This import is not collecting files"));
	}
	let name = s_opt(v, "fileName")
		.unwrap_or("")
		.rsplit(['/', '\\'])
		.next()
		.unwrap_or("")
		.trim();
	if matches!(name, "" | "bundle" | "." | "..")
		|| name.chars().count() > 200
		|| name.chars().any(char::is_control)
	{
		return Err(Error::validation("Give each file a name"));
	}
	let i = number(v, "partIndex")?;
	if !(0..1000).contains(&i) {
		return Err(Error::validation("A file has at most 1,000 parts"));
	}
	let raw = v["base64Part"]
		.as_str()
		.ok_or_else(|| Error::validation("A file part is not base64"))?;
	if raw.len() > 409600 {
		return Err(Error::validation(
			"Send files in parts of at most 307200 bytes",
		));
	}
	let mut total = BASE64
		.decode(raw)
		.map_err(|_| Error::validation("A file part is not base64"))?
		.len();
	if !r.file_names.0.iter().any(|n| n == name) {
		r.file_names.0.push(name.into())
	}
	if r.file_names.0.len() > 12 {
		return Err(Error::validation("An import takes at most 12 files"));
	}
	for b in blobs(tx, r.id).await? {
		if b.name == name && b.part_index == i as i32 {
			b.destroy(tx).await?;
		} else {
			total += (b.content.len() / 4 * 3)
				.checked_sub(b.content.len() - b.content.trim_end_matches('=').len())
				.ok_or_else(|| Error::validation("Invalid stored file part"))?;
		}
	}
	if total > MAX {
		return Err(Error::validation(LARGE));
	}
	NewDataImportBlob {
		data_import_id: r.id,
		name: name.into(),
		part_index: i as i32,
		content: raw.into(),
	}
	.insert(tx)
	.await?;
	r.error = None;
	Ok(())
}
fn decode(bytes: Vec<u8>) -> String {
	String::from_utf8(bytes)
		.unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect())
}
pub(super) fn files(
	names: &[String],
	blobs: &[DataImportBlob],
) -> Result<Vec<(String, String)>, String> {
	let mut files = vec![];
	let mut remaining = MAX;
	let mut entries = 0;
	for name in names {
		let mut bytes = Vec::new();
		for (i, b) in blobs.iter().filter(|b| b.name == *name).enumerate() {
			if b.part_index as usize != i {
				return Err(format!("{name} is missing a part. Add it again."));
			}
			BASE64
				.decode_vec(&b.content, &mut bytes)
				.map_err(|_| "Invalid file part")?;
			if bytes.len() > MAX {
				return Err(LARGE.into());
			}
		}
		if !name.to_lowercase().ends_with(".zip") {
			remaining = remaining.checked_sub(bytes.len()).ok_or(LARGE)?;
			files.push((name.clone(), decode(bytes)));
			continue;
		}
		let bad = "Invalid ZIP archive";
		// Bound central-directory allocation before the reader indexes the archive.
		// This also counts duplicate names that the index might coalesce.
		if bytes
			.windows(4)
			.filter(|w| *w == b"PK\x01\x02")
			.take(129)
			.count()
			> 128
		{
			return Err("Too many ZIP entries".into());
		}
		let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad)?;
		entries += zip.len();
		if entries > 128 {
			return Err("Too many ZIP entries".into());
		}
		zip.validate_header_consistency().map_err(|_| bad)?;
		let before = files.len();
		for i in 0..zip.len() {
			let f = zip.by_index(i).map_err(|_| bad)?;
			let path = f.name().map_err(|_| bad)?.into_owned();
			if f.enclosed_name().is_none()
				|| f.is_symlink()
				|| path.contains(['\\', ':', '\0'])
				|| path.split('/').any(|s| s == "..")
			{
				return Err("Unsafe ZIP path".into());
			}
			let lower = path.to_lowercase();
			if f.is_dir()
				|| lower.contains("__macosx")
				|| ![".csv", ".tsv", ".txt"].iter().any(|s| lower.ends_with(s))
			{
				continue;
			}
			let size = f.size();
			if size > remaining as u64 {
				return Err(LARGE.into());
			}
			let mut data = vec![];
			f.take(size + 1).read_to_end(&mut data).map_err(|_| bad)?;
			if data.len() as u64 != size {
				return Err(bad.into());
			}
			remaining -= data.len();
			files.push((path, decode(data)));
		}
		if before == files.len() {
			return Err(format!("{name} has no CSV files in it"));
		}
	}
	Ok(files)
}
