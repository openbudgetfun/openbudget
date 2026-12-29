//! Terminal output: tables, a little colour, and text made safe to print.

use std::io::IsTerminal;

use unicode_width::UnicodeWidthStr;

/// Text from the server or a file, without the characters that could move the
/// cursor, recolour the terminal or reorder what is on screen.
pub fn clean(text: &str) -> String {
	text.chars()
		.map(|c| if c.is_whitespace() { ' ' } else { c })
		.filter(|c| {
			!c.is_control()
				&& !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
		})
		.collect()
}

/// Whether to colour what goes to a stream.
fn colour(terminal: bool) -> bool {
	terminal
		&& std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
		&& std::env::var_os("TERM").is_none_or(|term| term != "dumb")
}

fn paint(on: bool, code: &str, text: &str) -> String {
	if on {
		format!("\x1b[{code}m{text}\x1b[0m")
	} else {
		text.to_owned()
	}
}

pub fn bold(text: &str) -> String {
	paint(colour(std::io::stdout().is_terminal()), "1", text)
}

pub fn dim(text: &str) -> String {
	paint(colour(std::io::stdout().is_terminal()), "2", text)
}

/// The word that starts an error, on the error stream.
pub fn error_label() -> String {
	paint(colour(std::io::stderr().is_terminal()), "1;31", "error:")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
	Left,
	Right,
}

/// Rows under headings, each column as wide as its widest cell.
pub struct Table {
	columns: Vec<(&'static str, Align)>,
	rows: Vec<Vec<String>>,
}

impl Table {
	pub fn new(columns: &[(&'static str, Align)]) -> Self {
		Self {
			columns: columns.to_vec(),
			rows: Vec::new(),
		}
	}

	pub fn row(&mut self, cells: impl IntoIterator<Item = String>) {
		let cells: Vec<String> = cells.into_iter().map(|cell| clean(&cell)).collect();
		debug_assert_eq!(cells.len(), self.columns.len());
		self.rows.push(cells);
	}

	pub fn is_empty(&self) -> bool {
		self.rows.is_empty()
	}

	fn lines(&self) -> Vec<String> {
		let headings: Vec<String> = self
			.columns
			.iter()
			.map(|(name, _)| (*name).to_owned())
			.collect();
		let widths: Vec<usize> = (0..self.columns.len())
			.map(|column| {
				self.rows
					.iter()
					.chain([&headings])
					.map(|row| row[column].width())
					.max()
					.unwrap_or(0)
			})
			.collect();
		[&headings]
			.into_iter()
			.chain(&self.rows)
			.map(|row| {
				let mut line = String::new();
				for (column, cell) in row.iter().enumerate() {
					let space = " ".repeat(widths[column] - cell.width());
					if column > 0 {
						line.push_str("  ");
					}
					match self.columns[column].1 {
						Align::Left => line.extend([cell.as_str(), &space]),
						Align::Right => line.extend([space.as_str(), cell]),
					}
				}
				line.trim_end().to_owned()
			})
			.collect()
	}

	pub fn print(&self) {
		for (index, line) in self.lines().iter().enumerate() {
			println!("{}", if index == 0 { dim(line) } else { line.clone() });
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn columns_line_up_whatever_the_script() {
		let mut table = Table::new(&[("NAME", Align::Left), ("BALANCE", Align::Right)]);
		table.row(["Everyday".into(), "£1,204.50".into()]);
		table.row(["日本円".into(), "-¥900".into()]);
		assert_eq!(
			table.lines(),
			[
				"NAME        BALANCE",
				"Everyday  £1,204.50",
				"日本円        -¥900"
			]
		);
	}

	#[test]
	fn text_cannot_drive_the_terminal() {
		assert_eq!(clean("Tesco\x1b[2J\x07"), "Tesco[2J");
		assert_eq!(clean("a\nb\tc"), "a b c");
		assert_eq!(clean("pay\u{202e}eur"), "payeur");
		assert_eq!(clean("Café 日本 👩‍👧"), "Café 日本 👩‍👧");
	}
}
