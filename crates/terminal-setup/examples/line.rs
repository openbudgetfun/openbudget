//! Prints the line a person would paste, so `tools/desktop/check-line.sh`
//! can run the real one: `line <macos|linux|windows> <home> <command>`.

use openbudget_terminal_setup::Place;
use openbudget_terminal_setup::Setup;
use openbudget_terminal_setup::System;

fn main() -> Result<(), &'static str> {
	let args: Vec<String> = std::env::args().skip(1).collect();
	let [system, home, command] = args.as_slice() else {
		return Err("usage: line <macos|linux|windows> <home> <command>");
	};
	let system = match system.as_str() {
		"macos" => System::MacOs,
		"linux" => System::Linux,
		"windows" => System::Windows,
		_ => return Err("unknown system"),
	};
	match Place::new(home, command).and_then(|place| place.setup(system)) {
		Some(Setup::Line(line)) => {
			println!("{line}");
			Ok(())
		}
		_ => Err("no line for this place"),
	}
}
