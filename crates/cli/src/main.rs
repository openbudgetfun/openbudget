//! `openbudget`: OpenBudget from a terminal.
//!
//! It signs in once, connects the AI app someone already uses, and reads and
//! adds to a budget. Everything about a budget goes through the server's MCP
//! tools, so the level chosen at sign-in is the only permission there is.

#![forbid(unsafe_code)]

mod auth;
mod callback;
mod connect;
mod data;
mod error;
mod http;
mod mcp;
mod store;
mod ui;

use std::io::Read;
use std::process::ExitCode;

use chrono::NaiveDate;
use clap::CommandFactory;
use clap::Parser;
use clap::Subcommand;
use clap_complete::Shell;
use serde_json::json;

use crate::auth::Session;
use crate::auth::SignedOut;
use crate::auth::Way;
use crate::error::Error;
use crate::error::Kind;
use crate::error::Result;
use crate::http::DEFAULT_SERVER;
use crate::http::Http;
use crate::http::Server;
use crate::store::Credential;
use crate::store::Level;
use crate::store::Store;
use crate::ui::clean;

const AFTER_HELP: &str = "\
Start here:
  openbudget login              Sign in with your browser
  openbudget connect            See which AI apps on this computer can use OpenBudget
  openbudget add 12.50 Tesco    Add what you just spent";

#[derive(Parser)]
#[command(
	name = "openbudget",
	version = env!("OPENBUDGET_RELEASE"),
	about = "Your budget from the terminal, and in the AI app you already use",
	after_help = AFTER_HELP,
	arg_required_else_help = true,
	propagate_version = false
)]
struct Cli {
	/// The OpenBudget server to use [default: the last one you signed in to]
	#[arg(
		long,
		global = true,
		env = "OPENBUDGET_SERVER",
		value_name = "ADDRESS",
		hide_env_values = true
	)]
	server: Option<String>,
	/// The budget to use, by name or id
	#[arg(long, global = true, value_name = "NAME")]
	budget: Option<String>,
	/// Print JSON instead of a table
	#[arg(long, global = true)]
	json: bool,
	#[command(subcommand)]
	command: Command,
}

#[derive(Subcommand)]
enum Command {
	/// Sign in to OpenBudget
	Login {
		/// The most this computer may do. You confirm it in your browser
		#[arg(long, value_enum, default_value_t = Level::Propose, conflicts_with = "token_stdin")]
		level: Level,
		/// Show the link without opening a browser
		#[arg(long, conflicts_with = "token_stdin")]
		no_browser: bool,
		/// Read an access token from standard input, for a computer with no browser
		#[arg(long)]
		token_stdin: bool,
	},
	/// Sign out and forget the sign-in
	Logout,
	/// Show who is signed in, where and what they may do
	Status,
	/// Add OpenBudget to an AI app, or list the apps found here
	Connect {
		app: Option<connect::App>,
		/// Show the change without making it
		#[arg(long, requires = "app")]
		print: bool,
		/// Make the change without asking
		#[arg(long, short, requires = "app", conflicts_with = "print")]
		yes: bool,
	},
	/// Serve OpenBudget to an app that only starts local MCP servers
	Mcp,
	/// List your budgets
	Budgets {
		/// Remember this budget for commands that do not name one
		#[arg(long = "use", value_name = "NAME")]
		remember: Option<String>,
	},
	/// List a budget's accounts and balances
	Accounts {
		/// Include closed accounts
		#[arg(long)]
		closed: bool,
	},
	/// Show a month of the envelope plan
	Envelopes {
		/// The month, such as 2026-12 [default: this month]
		#[arg(long, value_parser = data::month)]
		month: Option<i32>,
	},
	/// Search transactions, newest first
	Transactions {
		/// Text in the description or note
		text: Option<String>,
		/// The first day to include, such as 2026-12-01
		#[arg(long, value_name = "DATE", value_parser = data::date)]
		from: Option<NaiveDate>,
		/// The last day to include
		#[arg(long, value_name = "DATE", value_parser = data::date)]
		to: Option<NaiveDate>,
		/// How many to show, up to 50
		#[arg(long, default_value_t = 25, value_parser = clap::value_parser!(u8).range(1..=50))]
		limit: u8,
	},
	/// Add one transaction
	#[command(after_help = "Example:\n  openbudget add 12.50 Tesco --envelope Groceries")]
	Add {
		/// The amount, such as 12.50, in the account's currency
		amount: String,
		/// Who was paid, or who paid you
		payee: String,
		/// The envelope it comes out of
		#[arg(long, short, value_name = "NAME")]
		envelope: Option<String>,
		/// The account the money moved in [default: your only one in the plan]
		#[arg(long, short, value_name = "NAME")]
		account: Option<String>,
		/// When it happened, such as 2026-12-31 [default: today]
		#[arg(long, short, value_parser = data::date)]
		date: Option<NaiveDate>,
		/// A private note
		#[arg(long, short)]
		note: Option<String>,
		/// Money in instead of money out
		#[arg(long)]
		income: bool,
	},
	/// List every tool your sign-in may use, or describe one
	Tools { name: Option<String> },
	/// Run any tool and print its answer as JSON
	Call {
		tool: String,
		/// The tool's arguments as a JSON object, or - to read them from standard input
		#[arg(long, default_value = "{}", value_name = "JSON")]
		args: String,
	},
	/// Print a completion script for your shell
	Completions { shell: Shell },
}

fn main() -> ExitCode {
	let cli = Cli::parse();
	match run(cli) {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("{} {}", ui::error_label(), clean(&error.message));
			if let Some(next) = &error.next {
				eprintln!("{}", clean(next));
			}
			ExitCode::from(error.kind as u8)
		}
	}
}

/// The server named by the flag or the environment, else the last one signed
/// in to, else OpenBudget's own.
fn server(store: &Store, named: Option<&str>) -> Result<Server> {
	match named.filter(|name| !name.trim().is_empty()) {
		Some(name) => Server::parse(name),
		None => Server::parse(
			store
				.settings()?
				.server
				.as_deref()
				.unwrap_or(DEFAULT_SERVER),
		),
	}
}

fn run(cli: Cli) -> Result<()> {
	let Cli {
		server: named,
		budget,
		json,
		command,
	} = cli;
	if let Command::Completions { shell } = command {
		clap_complete::generate(
			shell,
			&mut Cli::command(),
			"openbudget",
			&mut std::io::stdout(),
		);
		return Ok(());
	}
	let store = Store::open()?;
	let server = server(&store, named.as_deref())?;
	let session = || Session::open(store.clone(), Http::new(server.clone()));
	let chosen = |session: &Session| data::budget(session, budget.as_deref());

	match command {
		Command::Login {
			level,
			no_browser,
			token_stdin,
		} => {
			let way = if token_stdin {
				Way::TokenStdin
			} else {
				Way::Browser {
					level,
					open: !no_browser,
				}
			};
			login(&store, &Http::new(server), &way, json)
		}
		Command::Logout => logout(&store, &Http::new(server), json),
		Command::Status => status(&session()?, json),
		Command::Connect { app: None, .. } => connect::list(&server, json),
		Command::Connect {
			app: Some(app),
			print,
			yes,
		} => connect::connect(app, &server, print, yes),
		Command::Mcp => mcp::serve(&session()?),
		Command::Budgets { remember } => data::budgets(&session()?, remember.as_deref(), json),
		Command::Accounts { closed } => {
			let session = session()?;
			data::accounts(&session, &chosen(&session)?, closed, json)
		}
		Command::Envelopes { month } => {
			let session = session()?;
			data::envelopes(&session, &chosen(&session)?, month, json)
		}
		Command::Transactions {
			text,
			from,
			to,
			limit,
		} => {
			let session = session()?;
			let search = data::Search {
				text: text.as_deref(),
				from,
				to,
				limit,
			};
			data::transactions(&session, &chosen(&session)?, &search, json)
		}
		Command::Add {
			amount,
			payee,
			envelope,
			account,
			date,
			note,
			income,
		} => {
			let session = session()?;
			data::require_write(&session)?;
			let new = data::NewTransaction {
				amount: &amount,
				payee: &payee,
				envelope: envelope.as_deref(),
				account: account.as_deref(),
				date,
				note: note.as_deref(),
				income,
			};
			data::add(&session, &chosen(&session)?, &new, json)
		}
		Command::Tools { name } => data::tools(&session()?, name.as_deref(), json),
		Command::Call { tool, args } => {
			let args = if args == "-" { read_stdin()? } else { args };
			data::call(&session()?, &tool, &args)
		}
		Command::Completions { .. } => Ok(()),
	}
}

fn read_stdin() -> Result<String> {
	let mut text = String::new();
	std::io::stdin()
		.read_to_string(&mut text)
		.map_err(|error| Error::failed(format!("Could not read standard input: {error}.")))?;
	Ok(text)
}

/// Who a sign-in is, in words.
fn person(credential: &Credential) -> String {
	match credential {
		Credential::OAuth {
			email: Some(email), ..
		} => clean(email),
		Credential::OAuth { email: None, .. } => "your OpenBudget account".to_owned(),
		Credential::Token { .. } => "an access token".to_owned(),
	}
}

fn login(store: &Store, http: &Http, way: &Way, as_json: bool) -> Result<()> {
	let (credential, place) =
		auth::login(store, http, way, |token| mcp::level_of_token(http, token))?;
	if as_json {
		println!(
			"{:#}",
			about(http.server(), &credential, store.describe(place))
		);
		return Ok(());
	}
	println!(
		"Signed in to {} as {}, with {}.",
		http.server().name(),
		person(&credential),
		credential.level().title()
	);
	println!("Your sign-in is kept in {}.", store.describe(place));
	Ok(())
}

fn about(server: &Server, credential: &Credential, kept_in: String) -> serde_json::Value {
	json!({
		"server": server.origin(),
		"email": credential.email(),
		"signIn": if matches!(credential, Credential::Token { .. }) { "token" } else { "browser" },
		"level": credential.level().name(),
		"keptIn": kept_in,
	})
}

fn logout(store: &Store, http: &Http, as_json: bool) -> Result<()> {
	let name = http.server().name();
	let (ended, message) = match auth::logout(store, http)? {
		SignedOut::Ended => (true, format!("Signed out of {name}.")),
		SignedOut::TokenForgotten => (
			false,
			format!(
				"This computer has forgotten your access token for {name}. The token still works until you \
				 revoke it in OpenBudget under More → Connected AI apps."
			),
		),
		SignedOut::OnlyHere(error) => {
			return Err(Error::new(
				Kind::Unreachable,
				format!(
					"This computer has forgotten your sign-in, but {name} could not be told. {}",
					error.message
				),
			)
			.next(
				"Disconnect \"OpenBudget command line\" in OpenBudget under More → Connected AI apps.",
			));
		}
	};
	if as_json {
		println!(
			"{:#}",
			json!({"server": http.server().origin(), "endedOnServer": ended})
		);
	} else {
		println!("{message}");
	}
	Ok(())
}

fn status(session: &Session, as_json: bool) -> Result<()> {
	// Asks the server, so a sign-in that has ended shows as ended.
	let level = session.level()?;
	let credential = session.credential();
	let server = session.http().server();
	let kept_in = session.store().describe(session.place());
	let budget = session
		.store()
		.settings()?
		.servers
		.remove(server.origin())
		.and_then(|known| known.budget);
	if as_json {
		let mut out = about(server, &credential, kept_in);
		out["level"] = json!(level.name());
		out["budget"] = json!(budget);
		println!("{out:#}");
		return Ok(());
	}
	println!("Server     {}", server.origin());
	println!("Signed in  as {}", person(&credential));
	println!("Level      {} ({})", level.title(), level.name());
	println!("Kept in    {kept_in}");
	if let Some(budget) = budget {
		println!("Budget     {}", clean(&budget.name));
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_command_line_is_well_formed() {
		Cli::command().debug_assert();
	}

	#[test]
	fn a_token_is_never_an_argument() {
		assert!(Cli::try_parse_from(["openbudget", "login", "--token-stdin", "obk_x"]).is_err());
		assert!(Cli::try_parse_from(["openbudget", "login", "--token", "obk_x"]).is_err());
	}
}
