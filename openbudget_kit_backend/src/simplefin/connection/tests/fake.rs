//! A provider held in memory, as SimpleFIN Bridge behaves: a token works
//! once, and one address answers for every bank.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::Method;

use super::*;
use crate::simplefin::address::AllowedHosts;
use crate::simplefin::client::Reply;
use crate::simplefin::client::Request;
use crate::simplefin::client::Transport;

pub(super) const HOST: &str = "bridge.example.org";
/// In every user name and password the provider makes.
pub(super) const CANARY: &str = "canary";

/// What a bank says of one payment: its id, when it posted, the amount, what
/// it was for and, from some banks, who was paid.
#[derive(Clone)]
pub(super) struct Payment {
	pub(super) id: String,
	pub(super) posted: Day,
	pub(super) amount: String,
	pub(super) name: String,
	pub(super) payee: Option<String>,
}

/// How far behind this provider's clock is, so that what happens now is
/// already there for a read that begins now. Its balances are as far behind:
/// a payment made after one was read is never from before it, also just after
/// midnight.
const BEHIND: chrono::Duration = chrono::Duration::seconds(5);

/// A payment `ago` days before now.
pub(super) fn paid(id: &str, ago: i64, amount: &str, name: &str) -> Payment {
	Payment {
		id: id.into(),
		posted: leptoskit_db::now() - chrono::Duration::days(ago) - BEHIND,
		amount: amount.into(),
		name: name.into(),
		payee: None,
	}
}

/// The same from a bank that says who was paid.
pub(super) fn paid_to(id: &str, ago: i64, amount: &str, payee: &str) -> Payment {
	Payment {
		payee: Some(payee.into()),
		..paid(id, ago, amount, &format!("CARD {payee} 0001"))
	}
}

#[derive(Clone)]
pub(super) struct Held {
	pub(super) bank: &'static str,
	pub(super) id: &'static str,
	pub(super) name: &'static str,
	pub(super) currency: &'static str,
	pub(super) balance: &'static str,
	/// How many days ago the balance was true.
	pub(super) age: i64,
	pub(super) payments: Vec<Payment>,
}

/// An account in pounds at `bank`.
pub(super) fn holds(
	bank: &'static str,
	id: &'static str,
	balance: &'static str,
	payments: Vec<Payment>,
) -> Held {
	Held {
		bank,
		id,
		name: "Current",
		currency: "GBP",
		balance,
		age: 0,
		payments,
	}
}

#[derive(Default)]
pub(super) struct World {
	/// Tokens nobody has claimed.
	unclaimed: HashSet<String>,
	/// The passwords that open the accounts, by user name.
	open: HashMap<String, String>,
	pub(super) accounts: Vec<Held>,
	pub(super) errors: Vec<Value>,
	/// What it answers a claim with instead, a status and a body.
	pub(super) claim: Option<(u16, &'static str)>,
	/// What it answers a read with instead.
	pub(super) status: Option<u16>,
	pub(super) down: bool,
	pub(super) slow: std::time::Duration,
	pub(super) claims: u32,
	/// How far back each read asked for, in days.
	asked: Vec<i64>,
	reading: u32,
	pub(super) most_at_once: u32,
}

impl World {
	pub(super) fn account(&mut self, id: &str) -> &mut Held {
		self.accounts.iter_mut().find(|held| held.id == id).unwrap()
	}

	/// Forgets everyone it let in, as when they switch OpenBudget off.
	pub(super) fn revoke(&mut self) {
		self.open.clear();
	}

	fn answer(&self, request: &Request<'_>) -> Reply {
		let status = |status| {
			Reply {
				status,
				body: Vec::new(),
			}
		};
		let access = request.access.expect("credentials go in the header");
		if self.open.get(&access.username) != Some(&access.password) {
			return status(403);
		}
		if let Some(refused) = self.status {
			return status(refused);
		}
		let (start, end) = window(request);
		assert!(end - start <= 90 * 86_400, "it asks for too much at once");
		let banks: HashSet<_> = self.accounts.iter().map(|held| held.bank).collect();
		let accounts: Vec<_> = self
			.accounts
			.iter()
			.map(|held| {
				let payments: Vec<_> = held
					.payments
					.iter()
					.filter(|p| (start..end).contains(&p.posted.timestamp()))
					.map(|p| {
						let mut sent = json!({
							"id": p.id, "posted": p.posted.timestamp(), "amount": p.amount, "description": p.name,
						});
						if let Some(payee) = &p.payee {
							sent["payee"] = json!(payee);
						}
						sent
					})
					.collect();
				let at = leptoskit_db::now() - chrono::Duration::days(held.age) - BEHIND;
				json!({
					"id": held.id, "conn_id": held.bank, "name": held.name, "currency": held.currency,
					"balance": held.balance, "balance-date": at.timestamp(), "transactions": payments,
				})
			})
			.collect();
		let banks: Vec<_> = banks
			.into_iter()
			.map(|bank| json!({"conn_id": bank, "name": bank, "org_name": bank}))
			.collect();
		let body = json!({"errlist": self.errors, "connections": banks, "accounts": accounts});
		Reply {
			status: 200,
			body: body.to_string().into_bytes(),
		}
	}
}

fn window(request: &Request<'_>) -> (i64, i64) {
	let query: HashMap<_, _> = request.url.query_pairs().into_owned().collect();
	assert_eq!(query["version"], "2");
	(
		query["start-date"].parse().unwrap(),
		query["end-date"].parse().unwrap(),
	)
}

#[derive(Clone, Default)]
pub(super) struct Bridge(Arc<Mutex<World>>);

impl Bridge {
	pub(super) fn set<T>(&self, change: impl FnOnce(&mut World) -> T) -> T {
		change(&mut self.0.lock().unwrap())
	}

	/// A token as the person copies it from the provider's page.
	pub(super) fn token(&self) -> String {
		let code = format!("{CANARY}{}", Uuid::new_v4().simple());
		self.set(|world| world.unclaimed.insert(code.clone()));
		STANDARD.encode(format!("https://{HOST}/simplefin/claim/{code}"))
	}

	/// How far back each read since the last look asked for, in days.
	pub(super) fn asked(&self) -> Vec<i64> {
		self.set(|world| std::mem::take(&mut world.asked))
	}

	/// The way to this provider, for a server that allows `host`.
	pub(super) fn config(&self, host: &str) -> Config {
		let hosts = AllowedHosts::parse(host).unwrap();
		let client = Client::over(hosts, Arc::new(self.clone()));
		Config::new(client, KEY.into()).unwrap()
	}
}

#[async_trait]
impl Transport for Bridge {
	async fn send(&self, request: Request<'_>) -> std::result::Result<Reply, SimplefinError> {
		assert_eq!(request.url.host_str(), Some(HOST));
		assert!(request.url.username().is_empty() && request.url.password().is_none());
		if request.method == Method::POST {
			let code = request.url.path_segments().unwrap().next_back().unwrap();
			let claimed = self.set(|world| {
				world.claims += 1;
				world.unclaimed.remove(code)
			});
			tokio::time::sleep(self.set(|world| world.slow)).await;
			return self.set(|world| {
				if world.down {
					return Err(SimplefinError::Unreachable);
				}
				let (status, body) = match world.claim {
					Some((status, body)) => (status, body.to_owned()),
					None if !claimed => (403, String::new()),
					None => {
						let [user, pass] = ["user", "pass"]
							.map(|kind| format!("{kind}{CANARY}{}", Uuid::new_v4()));
						world.open.insert(user.clone(), pass.clone());
						(200, format!("https://{user}:{pass}@{HOST}/simplefin"))
					}
				};
				Ok(Reply {
					status,
					body: body.into_bytes(),
				})
			});
		}
		let slow = self.set(|world| {
			let (start, _) = window(&request);
			world
				.asked
				.push((leptoskit_db::now().timestamp() - start) / 86_400);
			world.reading += 1;
			world.most_at_once = world.most_at_once.max(world.reading);
			world.slow
		});
		tokio::time::sleep(slow).await;
		self.set(|world| {
			world.reading -= 1;
			if world.down {
				return Err(SimplefinError::Unreachable);
			}
			Ok(world.answer(&request))
		})
	}
}
