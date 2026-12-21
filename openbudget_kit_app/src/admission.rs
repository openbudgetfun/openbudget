//! One mobile rollout admission per operation.
//! Completing an unused grant releases its token, never the host's durable hold.

use futures::future::LocalBoxFuture;

#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)
))]
pub(crate) mod readiness;

pub(crate) struct Permit(Option<LocalBoxFuture<'static, ()>>);
type Check = LocalBoxFuture<'static, Result<Permit, &'static str>>;

impl Permit {
	pub(crate) fn disabled() -> Self {
		Self(None)
	}

	pub(crate) async fn settle(self) {
		if let Some(checkpoint) = self.0 {
			checkpoint.await;
		}
	}
}

pub(crate) fn check() -> Option<Check> {
	begin(true)
}

/// Sign-in and recovery can ask for a hold without triggering restrictions
/// on new sensitive work. The caller still owns the live permit if granted.
pub(crate) fn recovery() -> Option<Check> {
	begin(false)
}

#[cfg(all(
	target_arch = "wasm32",
	feature = "native",
	any(feature = "ios", feature = "android"),
	not(feature = "web"),
	not(test)
))]
fn begin(sensitive: bool) -> Option<Check> {
	use leptoskit_bridge::guest::rollout;
	use leptoskit_bridge::guest::rollout::Admission;
	use leptoskit_bridge::guest::rollout::Connectivity;
	use leptoskit_bridge::guest::rollout::Work;

	Some(Box::pin(async move {
		// The app has no verified network or store reachability signal.
		let connectivity = Connectivity::Offline;
		match rollout::begin(Work::InFlight, sensitive, connectivity).await {
			Ok(Admission::Disabled) => Ok(Permit::disabled()),
			Ok(Admission::Denied(_)) => Err(feedback::DENIED),
			Err(_) => Err(feedback::UNAVAILABLE),
			Ok(Admission::Granted { token, .. }) => Ok(Permit(Some(Box::pin(async move {
				// The host retains outstanding work on failure. Never retry a
				// financial operation or acknowledge other work from this operation.
				let _ = rollout::complete(&token, connectivity).await;
			})))),
		}
	}))
}

#[cfg(any(
	test,
	not(all(
		target_arch = "wasm32",
		feature = "native",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	))
))]
fn begin(_sensitive: bool) -> Option<Check> {
	#[cfg(test)]
	{
		LAST_SENSITIVE.set(Some(_sensitive));
		NEXT.take()
	}
	#[cfg(not(test))]
	{
		None
	}
}

#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		feature = "native",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)
))]
pub(super) mod feedback {
	pub const DENIED: &str =
		"Submission paused. Keep your draft and check for an app update before trying again.";
	pub const UNAVAILABLE: &str =
		"Could not check app readiness. Nothing was sent. Keep your draft and try again later.";
}

#[cfg(test)]
thread_local! {
	static NEXT: std::cell::RefCell<Option<Check>> = const { std::cell::RefCell::new(None) };
	pub(crate) static LAST_SENSITIVE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(super) fn next(check: impl Future<Output = Result<Permit, &'static str>> + 'static) {
	assert!(NEXT.replace(Some(Box::pin(check))).is_none());
}

#[cfg(test)]
pub(super) fn grant(checkpoint: impl Future<Output = ()> + 'static) -> Permit {
	Permit(Some(Box::pin(checkpoint)))
}
