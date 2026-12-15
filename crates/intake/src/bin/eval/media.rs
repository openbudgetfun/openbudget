use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use anyhow::Context;
use anyhow::Result;
use anyhow::ensure;
use serde::Deserialize;
use serde::Serialize;

use crate::fixtures::Fixture;

pub const PDF: &str = "document.pdf";

const LAYOUT: &str = r#"
#set page(paper: "a4", margin: (x: 25mm, y: 21mm))
#set text(font: ("DejaVu Sans Mono", "Liberation Mono", "New Computer Modern Mono"), size: 11pt)
#let contents = read("document.txt")
#if contents != "" { raw(contents, block: true) } else { v(1pt) }
"#;

pub struct Media {
	images: Vec<PathBuf>,
	dir: PathBuf,
	pub pdf_text: Option<String>,
	pub ocr_text: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
	images: Vec<String>,
	pdf_text: Option<String>,
	ocr_text: Option<String>,
}

impl Media {
	pub fn render(dir: &Path, fixture: &Fixture) -> Result<Self> {
		fs::write(dir.join("document.txt"), &fixture.text)?;
		fs::write(dir.join("render.typ"), LAYOUT)?;
		tool(dir, "typst", &["compile", "render.typ", PDF])?;
		tool(
			dir,
			"pdftoppm",
			&["-gray", "-scale-to", "2200", "-png", PDF, "page"],
		)?;

		let mut images = Vec::new();
		for entry in fs::read_dir(dir)? {
			let path = entry?.path();
			if path
				.file_name()
				.and_then(|name| name.to_str())
				.is_some_and(|name| name.starts_with("page-") && name.ends_with(".png"))
			{
				images.push(path);
			}
		}
		images.sort_unstable();
		ensure!(!images.is_empty(), "renderer returned no pages");

		Ok(Self {
			images,
			dir: dir.to_owned(),
			pdf_text: None,
			ocr_text: None,
		})
	}

	pub fn prepare_text(&mut self, pdf_text: bool, ocr_text: bool, locale: &str) -> Result<()> {
		if pdf_text {
			self.pdf_text = Some(self.pdf_text()?);
		}

		if ocr_text {
			self.ocr_text = Some(self.ocr_text(locale)?);
		}

		Ok(())
	}

	pub fn save(&self) -> Result<()> {
		let manifest = Manifest {
			images: self.images().map(str::to_owned).collect(),
			pdf_text: self.pdf_text.clone(),
			ocr_text: self.ocr_text.clone(),
		};
		fs::write(
			self.dir.join("prepared.json"),
			serde_json::to_vec(&manifest)?,
		)?;

		Ok(())
	}

	pub fn load(dir: &Path, fixture: &Fixture, pdf_text: bool, ocr_text: bool) -> Result<Self> {
		ensure!(
			fs::read_to_string(dir.join("document.txt"))? == fixture.text,
			"prepared fixture text differs"
		);
		let manifest: Manifest = serde_json::from_slice(&fs::read(dir.join("prepared.json"))?)?;
		ensure!(
			!manifest.images.is_empty(),
			"prepared fixture has no image pages"
		);
		ensure!(
			(pdf_text == manifest.pdf_text.is_some()) && (ocr_text == manifest.ocr_text.is_some()),
			"prepared extraction routes differ from the saved probes"
		);
		check_signature(&dir.join(PDF), b"%PDF-")?;
		let mut images = Vec::with_capacity(manifest.images.len());

		for image in manifest.images {
			ensure!(
				image
					.strip_prefix("page-")
					.and_then(|name| name.strip_suffix(".png"))
					.is_some_and(|page| {
						!page.is_empty() && page.bytes().all(|byte| byte.is_ascii_digit())
					}),
				"invalid prepared page name"
			);
			let path = dir.join(image);
			check_signature(&path, b"\x89PNG\r\n\x1a\n")?;
			images.push(path);
		}

		Ok(Self {
			images,
			dir: dir.to_owned(),
			pdf_text: manifest.pdf_text,
			ocr_text: manifest.ocr_text,
		})
	}

	pub fn directory(&self) -> &Path {
		&self.dir
	}

	pub fn images(&self) -> impl Iterator<Item = &str> {
		self.images
			.iter()
			.filter_map(|path| path.file_name()?.to_str())
	}

	fn pdf_text(&self) -> Result<String> {
		tool(
			&self.dir,
			"pdftotext",
			&["-layout", "-enc", "UTF-8", PDF, "-"],
		)
	}

	fn ocr_text(&self, locale: &str) -> Result<String> {
		let mut pages = Vec::new();
		let languages = if locale == "de-DE" { "deu+eng" } else { "eng" };

		for image in self.images() {
			pages.push(tool(
				&self.dir,
				"tesseract",
				&[image, "stdout", "-l", languages, "--psm", "6"],
			)?);
		}

		Ok(pages.join("\x0c"))
	}
}

fn check_signature(path: &Path, signature: &[u8]) -> Result<()> {
	let mut file = fs::File::open(path)
		.with_context(|| format!("missing prepared media {}", path.display()))?;
	let mut prefix = vec![0; signature.len()];
	file.read_exact(&mut prefix)?;
	ensure!(
		prefix == signature,
		"invalid prepared media {}",
		path.display()
	);

	Ok(())
}

fn tool(dir: &Path, name: &str, args: &[&str]) -> Result<String> {
	let output = Command::new(name)
		.current_dir(dir)
		.args(args)
		.output()
		.with_context(|| format!("could not launch {name}"))?;
	ensure!(
		output.status.success(),
		"{name}: {}",
		String::from_utf8_lossy(&output.stderr).trim()
	);

	String::from_utf8(output.stdout).with_context(|| format!("non-UTF-8 output from {name}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn prepared_media_can_be_loaded_without_tools_and_requires_every_page() -> Result<()> {
		let fixture = crate::fixtures::load()?.remove(0);
		let dir = tempfile::tempdir()?;
		let page = dir.path().join("page-1.png");
		fs::write(dir.path().join("document.txt"), &fixture.text)?;
		fs::write(dir.path().join(PDF), b"%PDF-fixture header")?;
		fs::write(&page, b"\x89PNG\r\n\x1a\nfixture header")?;
		Media {
			images: vec![page.clone()],
			dir: dir.path().to_owned(),
			pdf_text: Some(String::new()),
			ocr_text: None,
		}
		.save()?;

		let loaded = Media::load(dir.path(), &fixture, true, false)?;
		assert_eq!(loaded.images().collect::<Vec<_>>(), ["page-1.png"]);
		assert_eq!(loaded.pdf_text.as_deref(), Some(""));
		fs::remove_file(page)?;
		assert!(Media::load(dir.path(), &fixture, true, false).is_err());

		Ok(())
	}
}
