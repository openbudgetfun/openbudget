use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use anyhow::Context;
use anyhow::Result;
use anyhow::ensure;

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
		})
	}

	pub fn images(&self) -> impl Iterator<Item = &str> {
		self.images
			.iter()
			.filter_map(|path| path.file_name()?.to_str())
	}

	pub fn pdf_text(&self) -> Result<String> {
		tool(
			&self.dir,
			"pdftotext",
			&["-layout", "-enc", "UTF-8", PDF, "-"],
		)
	}

	pub fn ocr_text(&self, locale: &str) -> Result<String> {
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
