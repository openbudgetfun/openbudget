//! What the Windows runner installs itself. LeptosKit's generated Windows
//! registrant registers no runtime plugins at this release, and two of the
//! plugins the other hosts get have no Windows handler upstream:
//!
//! - `document-picker` ships only a direct `desktop::pick(parent, options)`
//!   call, not a bridge handler, so [`picker::DocumentPicker`] answers the
//!   guest's `pick` with it.
//! - Inbound links: [`links::from_args`] fills LeptosKit's `deep-link` queue
//!   from the link Windows starts the app with, and [`protocol`] registers
//!   the `openbudget:` scheme for the signed-in user.
//!
//! Both the Windows and Linux runners also install [`terminal::Terminal`],
//! which says where the `openbudget` command that came with the app is.
//!
//! `web-browser` declares itself unavailable on every desktop upstream; the
//! app falls back to the system browser through `linking`, as on macOS and
//! Linux.

pub mod links;
#[cfg(any(
	target_os = "windows",
	target_os = "macos",
	all(target_os = "linux", not(target_env = "ohos"))
))]
pub mod picker;
pub mod protocol;
pub mod terminal;
