//! Copies text for the guest. LeptosKit's own clipboard plugin speaks only
//! X11 as it is built here, which a Wayland desktop can ignore. GTK's
//! clipboard works on both, so this answers the same plugin with it.

use leptoskit::gtk::gtk::gdk;
use leptoskit::gtk::gtk::prelude::*;
use leptoskit_bridge::Bytes;
use leptoskit_bridge::Error;
use leptoskit_bridge::MethodId;
use leptoskit_bridge::Plugin;

/// The method LeptosKit's `clipboard` plugin writes text with.
const WRITE_TEXT: MethodId = MethodId(1);

/// The guest can copy text; it cannot read what was copied elsewhere.
pub(crate) struct Clipboard;

impl Plugin for Clipboard {
	fn name(&self) -> &'static str {
		"clipboard"
	}

	fn methods(&self) -> &'static [MethodId] {
		&[WRITE_TEXT]
	}

	fn invoke(&mut self, method: MethodId, payload: Bytes) -> Result<Bytes, Error> {
		if method != WRITE_TEXT {
			return Err(Error::Unavailable);
		}
		let text = std::str::from_utf8(&payload).map_err(|_| Error::InvalidArgument)?;
		let display = gdk::Display::default().ok_or(Error::Unavailable)?;
		display.clipboard().set_text(text);
		Ok(Bytes::new())
	}
}
