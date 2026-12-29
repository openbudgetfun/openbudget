//! Every email OpenBudget sends, laid out with `leptoskit_email`.
//!
//! [`letters`] holds OpenBudget's own emails, which share one look. Invoices
//! and their reminders, in [`invoice`], go to someone else's customers and
//! carry that business's name, logo and colour instead.
//!
//! Nothing here reads a database, sends an email or knows who receives one,
//! so it builds and tests in seconds. See every email, with invented data, on
//! one page:
//!
//! ```sh
//! cargo run --locked -p openbudget-mail --example gallery
//! ```

pub mod address;
pub mod invoice;
pub mod letters;
pub mod samples;
mod shell;

/// An email with everything but its recipient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
	pub subject: String,
	pub text: String,
	pub html: String,
}
