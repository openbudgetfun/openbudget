//! Registers the `openbudget:` scheme with Windows for the signed-in user,
//! so a link such as `openbudget://join?invite=…` starts this app with the
//! link as its argument. Per user (`HKEY_CURRENT_USER\Software\Classes`), so
//! no administrator is needed, and written on each start so the command
//! follows the app when it moves.

/// One registry value: the key under `HKEY_CURRENT_USER`, the value's name
/// (empty for the key's default value) and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	/// Key path under `HKEY_CURRENT_USER`.
	pub key: String,
	/// Value name; empty for the default value.
	pub name: &'static str,
	/// The value, stored as `REG_SZ`.
	pub value: String,
}

/// The values that claim the scheme for the program at `exe`.
#[must_use]
pub fn entries(exe: &str) -> Vec<Entry> {
	let base = format!(r"Software\Classes\{}", crate::links::SCHEME);
	vec![
		Entry {
			key: base.clone(),
			name: "",
			value: "URL:OpenBudget".into(),
		},
		Entry {
			key: base.clone(),
			name: "URL Protocol",
			value: String::new(),
		},
		Entry {
			key: format!(r"{base}\shell\open\command"),
			name: "",
			// Quoted, so a path with spaces stays one argument and the link
			// arrives as exactly one more.
			value: format!("\"{exe}\" \"%1\""),
		},
	]
}

/// Writes [`entries`] for the running program. A failure leaves links in
/// the browser; it never stops the app.
///
/// # Errors
///
/// The program's path is unknown, or Windows refused a key or value.
#[cfg(target_os = "windows")]
pub fn register() -> Result<(), std::io::Error> {
	let exe = std::env::current_exe()?;
	let exe = exe
		.to_str()
		.ok_or_else(|| std::io::Error::other("the program's path is not text"))?;
	for entry in entries(exe) {
		write(&entry)?;
	}
	Ok(())
}

#[cfg(target_os = "windows")]
fn write(entry: &Entry) -> Result<(), std::io::Error> {
	use windows::Win32::Foundation::ERROR_SUCCESS;
	use windows::Win32::System::Registry::HKEY;
	use windows::Win32::System::Registry::HKEY_CURRENT_USER;
	use windows::Win32::System::Registry::KEY_WRITE;
	use windows::Win32::System::Registry::REG_OPTION_NON_VOLATILE;
	use windows::Win32::System::Registry::REG_SZ;
	use windows::Win32::System::Registry::RegCloseKey;
	use windows::Win32::System::Registry::RegCreateKeyExW;
	use windows::Win32::System::Registry::RegSetValueExW;
	use windows::core::PCWSTR;

	fn wide(text: &str) -> Vec<u16> {
		text.encode_utf16().chain(std::iter::once(0)).collect()
	}

	let key = wide(&entry.key);
	let name = wide(entry.name);
	let value = wide(&entry.value);
	let bytes: Vec<u8> = value.iter().flat_map(|unit| unit.to_le_bytes()).collect();
	let mut handle = HKEY::default();
	// SAFETY: every pointer is to a NUL-terminated buffer that outlives the
	// call, and `handle` is closed below whether or not the value is set.
	unsafe {
		let created = RegCreateKeyExW(
			HKEY_CURRENT_USER,
			PCWSTR(key.as_ptr()),
			None,
			PCWSTR::null(),
			REG_OPTION_NON_VOLATILE,
			KEY_WRITE,
			None,
			&raw mut handle,
			None,
		);
		if created != ERROR_SUCCESS {
			return Err(std::io::Error::from_raw_os_error(created.0 as i32));
		}
		let set = RegSetValueExW(handle, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&bytes));
		let _ = RegCloseKey(handle);
		if set != ERROR_SUCCESS {
			return Err(std::io::Error::from_raw_os_error(set.0 as i32));
		}
	}
	Ok(())
}

/// The app's window as the parent of the file dialog.
#[cfg(target_os = "windows")]
#[derive(Debug, Clone, Copy)]
pub struct Parent(std::num::NonZeroIsize);

#[cfg(target_os = "windows")]
impl Parent {
	/// The window `hwnd`, or `None` for a null handle.
	#[must_use]
	pub fn new(hwnd: isize) -> Option<Self> {
		std::num::NonZeroIsize::new(hwnd).map(Self)
	}
}

#[cfg(target_os = "windows")]
impl raw_window_handle::HasWindowHandle for Parent {
	fn window_handle(
		&self,
	) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
		let raw = raw_window_handle::Win32WindowHandle::new(self.0);
		// SAFETY: the runner owns this window for the whole process and
		// installs the picker after creating it, so the handle outlives
		// every dialog it parents.
		Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw.into()) })
	}
}

#[cfg(target_os = "windows")]
impl raw_window_handle::HasDisplayHandle for Parent {
	fn display_handle(
		&self,
	) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
		Ok(raw_window_handle::DisplayHandle::windows())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_scheme_starts_the_program_with_the_link_as_one_argument() {
		let entries = entries(r"C:\Program Files\OpenBudget\openbudget-kit-windows.exe");
		assert_eq!(
			entries,
			vec![
				Entry {
					key: r"Software\Classes\openbudget".into(),
					name: "",
					value: "URL:OpenBudget".into(),
				},
				Entry {
					key: r"Software\Classes\openbudget".into(),
					name: "URL Protocol",
					value: String::new(),
				},
				Entry {
					key: r"Software\Classes\openbudget\shell\open\command".into(),
					name: "",
					value: r#""C:\Program Files\OpenBudget\openbudget-kit-windows.exe" "%1""#
						.into(),
				},
			]
		);
	}
}
