//! The companies whose setup tokens a server can take, as a person meets
//! them. The server names only their hosts, and what is said here comes from
//! their own pages.

use openbudget_messages::En;
use openbudget_messages::Messages;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
	/// <https://beta-bridge.simplefin.org/info/developers> and
	/// <https://beta-bridge.simplefin.org/search-institutions>.
	Simplefin,
	/// <https://lunchflow.app/docs/guides/destinations/simplefin-bridge>.
	Lunchflow,
	/// Another one, which a server of someone's own accepts.
	Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Provider {
	pub(super) name: String,
	kind: Kind,
}

impl Provider {
	/// Whose host `host` is.
	pub(super) fn of(host: &str) -> Self {
		let belongs = |to: &str| {
			host.strip_suffix(to)
				.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
		};
		let (name, kind) = if belongs("simplefin.org") {
			("SimpleFIN Bridge", Kind::Simplefin)
		} else if belongs("lunchflow.app") {
			("Lunch Flow", Kind::Lunchflow)
		} else {
			(host, Kind::Other)
		};
		Self {
			name: name.to_owned(),
			kind,
		}
	}

	/// Those behind `hosts`, each once.
	pub(super) fn all(hosts: &[String]) -> Vec<Self> {
		let mut all = Vec::new();
		for provider in hosts.iter().map(|host| Self::of(host)) {
			if !all.contains(&provider) {
				all.push(provider);
			}
		}
		all
	}

	/// Whether it may reach banks in `country`.
	pub(super) fn covers(&self, country: &str) -> bool {
		self.kind != Kind::Simplefin || matches!(country, "US" | "CA")
	}

	pub(super) fn covers_about(&self) -> Option<&'static str> {
		match self.kind {
			Kind::Simplefin => Some(En.bank_token_simplefin_covers()),
			Kind::Lunchflow => Some(En.bank_token_lunchflow_covers()),
			Kind::Other => None,
		}
	}

	/// Its name with where its banks are.
	pub(super) fn named(&self) -> String {
		match self.kind {
			Kind::Simplefin => En.bank_token_named(&self.name, En.bank_token_simplefin_places()),
			Kind::Lunchflow => En.bank_token_named(&self.name, En.bank_token_lunchflow_places()),
			Kind::Other => self.name.clone(),
		}
	}

	/// Where a person signs up and makes a token.
	pub(super) fn site(&self) -> Option<&'static str> {
		match self.kind {
			Kind::Simplefin => Some("https://bridge.simplefin.org/simplefin/create"),
			Kind::Lunchflow => Some("https://lunchflow.app/"),
			Kind::Other => None,
		}
	}

	/// Where it says what it charges.
	pub(super) fn prices(&self) -> Option<&'static str> {
		match self.kind {
			Kind::Simplefin => Some("https://beta-bridge.simplefin.org/"),
			Kind::Lunchflow => Some("https://lunchflow.app/docs/guides/account/pricing"),
			Kind::Other => None,
		}
	}

	pub(super) fn sign_up(&self) -> &'static str {
		match self.kind {
			Kind::Simplefin => En.bank_token_simplefin_sign_up(),
			Kind::Lunchflow => En.bank_token_lunchflow_sign_up(),
			Kind::Other => En.bank_token_other_sign_up(),
		}
	}

	pub(super) fn make_token(&self) -> &'static str {
		match self.kind {
			Kind::Simplefin => En.bank_token_simplefin_how(),
			Kind::Lunchflow => En.bank_token_lunchflow_how(),
			Kind::Other => En.bank_token_other_how(),
		}
	}
}

/// The companies in one phrase, such as "SimpleFIN Bridge (US and Canada)".
pub(super) fn listed(providers: &[Provider]) -> String {
	let mut names = providers.iter().map(Provider::named);
	let first = names.next().unwrap_or_default();
	names.fold(first, |all, next| En.bank_token_either(&all, &next))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_host_is_the_companys_only_when_it_is_under_its_name() {
		for host in [
			"simplefin.org",
			"bridge.simplefin.org",
			"beta-bridge.simplefin.org",
		] {
			assert_eq!(Provider::of(host).name, "SimpleFIN Bridge", "{host}");
		}
		assert_eq!(Provider::of("api.lunchflow.app").name, "Lunch Flow");
		for host in ["notsimplefin.org", "simplefin.org.example", ""] {
			let other = Provider::of(host);
			assert_eq!((other.name.as_str(), other.site()), (host, None));
		}
	}

	#[test]
	fn each_company_is_named_once_with_where_its_banks_are() {
		let hosts = |hosts: &[&str]| {
			let hosts = hosts.iter().map(|host| (*host).to_owned());
			Provider::all(&hosts.collect::<Vec<_>>())
		};
		let bridge = hosts(&["bridge.simplefin.org", "beta-bridge.simplefin.org"]);
		assert_eq!(listed(&bridge), "SimpleFIN Bridge (US and Canada)");
		assert!(bridge[0].covers("US") && !bridge[0].covers("GB"));
		assert_eq!(
			listed(&hosts(&["bridge.simplefin.org", "lunchflow.app"])),
			"SimpleFIN Bridge (US and Canada) or Lunch Flow (UK, Europe and more)"
		);
		assert_eq!(listed(&[]), "");
	}
}
