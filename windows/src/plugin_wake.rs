//! Delivers worker wakeups to the owning Win32 event loop.

use std::os::windows::io::AsRawHandle;
use std::os::windows::io::FromRawHandle;
use std::os::windows::io::OwnedHandle;
use std::sync::Arc;
use std::time::Duration;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Foundation::WAIT_FAILED;
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::System::Threading::SetEvent;
use windows::Win32::UI::WindowsAndMessaging::MWMO_INPUTAVAILABLE;
use windows::Win32::UI::WindowsAndMessaging::MsgWaitForMultipleObjectsEx;
use windows::Win32::UI::WindowsAndMessaging::QS_ALLINPUT;
use windows::core::PCWSTR;

/// An auto-reset event retains a wake even if a reply arrives before the UI waits.
pub(crate) struct PluginWake(Arc<OwnedHandle>);

impl PluginWake {
	pub(crate) fn new() -> windows::core::Result<Self> {
		// SAFETY: The unnamed event has no security attributes; a successful call
		// transfers its handle to OwnedHandle, which closes it exactly once.
		let event = unsafe { CreateEventW(None, false, false, PCWSTR::null())? };
		Ok(Self(Arc::new(unsafe {
			OwnedHandle::from_raw_handle(event.0)
		})))
	}

	/// The bridge can signal this from a worker after the window has closed.
	pub(crate) fn notify(&self) -> impl Fn() + Send + Sync + 'static {
		let event = Arc::clone(&self.0);
		move || {
			// SAFETY: The worker holds an owning reference to the event.
			if let Err(error) = unsafe { SetEvent(HANDLE(event.as_raw_handle())) } {
				eprintln!("application plugin wake: {error}");
			}
		}
	}

	/// Waits for a plugin, native input, or the existing frame/timer deadline.
	pub(crate) fn wait(&self, timeout: Option<Duration>) -> windows::core::Result<()> {
		let timeout = timeout.map_or(INFINITE, |delay| {
			delay
				.as_nanos()
				.div_ceil(1_000_000)
				.min(u128::from(INFINITE - 1)) as u32
		});
		let events = [HANDLE(self.0.as_raw_handle())];
		// SAFETY: The event stays open during the wait, on the window's thread.
		let result = unsafe {
			MsgWaitForMultipleObjectsEx(Some(&events), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
		};

		if result == WAIT_FAILED {
			return Err(windows::core::Error::from_win32());
		}

		Ok(())
	}
}
