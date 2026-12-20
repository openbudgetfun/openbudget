//! Plain-words descriptions for Solana transactions. A port of
//! `solana_transaction_interpreter.dart`.

use serde_json::Value;

/// One SOL movement in an enhanced transaction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativeTransfer {
	pub from_user_account: String,
	pub to_user_account: String,
	pub amount: i64,
}

/// One token movement in an enhanced transaction. `token_amount` is the
/// whole-unit estimate. The raw item retains the provider's precision.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TokenTransfer {
	pub from_user_account: String,
	pub to_user_account: String,
	pub from_token_account: String,
	pub to_token_account: String,
	pub token_amount: num_bigint::BigInt,
	pub mint: Option<String>,
	pub token_standard: Option<String>,
	/// The item exactly as the provider sent it, kept for storage.
	pub raw: Value,
}

/// A Helius enhanced transaction, as far as OpenBudget reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnhancedTransaction {
	pub description: Option<String>,
	pub tx_type: String,
	pub source: String,
	pub signature: String,
	pub slot: i64,
	pub timestamp: Option<i64>,
	pub native_transfers: Vec<NativeTransfer>,
	pub token_transfers: Vec<TokenTransfer>,
	/// Program id of each top-level instruction.
	pub instructions: Vec<Option<String>>,
	pub raw: Value,
}

/// A description and how far it can be trusted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interpretation {
	pub description: String,
	pub confidence: &'static str,
}

#[derive(Default)]
struct Flow {
	native_in_count: u32,
	native_out_count: u32,
	native_in_lamports: i128,
	native_out_lamports: i128,
	token_in_count: u32,
	token_out_count: u32,
}

fn wallet_flow(tx: &EnhancedTransaction, wallet: &str) -> Flow {
	let mut flow = Flow::default();
	for transfer in &tx.native_transfers {
		if transfer.to_user_account == wallet {
			flow.native_in_count += 1;
			flow.native_in_lamports += i128::from(transfer.amount);
		}
		if transfer.from_user_account == wallet {
			flow.native_out_count += 1;
			flow.native_out_lamports += i128::from(transfer.amount);
		}
	}
	for transfer in &tx.token_transfers {
		if transfer.to_user_account == wallet {
			flow.token_in_count += 1;
		}
		if transfer.from_user_account == wallet {
			flow.token_out_count += 1;
		}
	}
	flow
}

fn format_lamports(lamports: i128) -> String {
	let magnitude = lamports.unsigned_abs();
	let (places, step) = if magnitude >= 1_000_000_000 {
		(4, 100_000)
	} else {
		(6, 1_000)
	};
	let units = (magnitude + step / 2) / step;
	let scale = 1_000_000_000 / step;
	let formatted = format!(
		"{}{}.{:0places$}",
		if lamports < 0 { "-" } else { "" },
		units / scale,
		units % scale
	);
	let formatted = formatted.trim_end_matches('0');
	let formatted = formatted.strip_suffix('.').unwrap_or(formatted);
	format!("{formatted} SOL")
}

fn flow_summary(flow: &Flow) -> String {
	let mut segments = Vec::new();
	if flow.native_in_count > 0 {
		segments.push(format!(
			"SOL in {}",
			format_lamports(flow.native_in_lamports)
		));
	}
	if flow.native_out_count > 0 {
		segments.push(format!(
			"SOL out {}",
			format_lamports(flow.native_out_lamports)
		));
	}
	if flow.token_in_count > 0 {
		segments.push(format!("{} token in", flow.token_in_count));
	}
	if flow.token_out_count > 0 {
		segments.push(format!("{} token out", flow.token_out_count));
	}
	if segments.is_empty() {
		String::new()
	} else {
		format!(" ({})", segments.join(", "))
	}
}

fn friendly_source(source: &str) -> String {
	match source.to_lowercase().as_str() {
		"jupiter" => "Jupiter",
		"raydium" => "Raydium",
		"orca" => "Orca",
		"pumpfun" => "Pump.fun",
		"magiceden" => "Magic Eden",
		"tensor" => "Tensor",
		"system_program" => "System Program",
		"token_program" => "SPL Token Program",
		"token_2022" => "SPL Token 2022 Program",
		_ => return source.to_owned(),
	}
	.to_owned()
}

fn friendly_program(program: Option<&str>) -> Option<&'static str> {
	let program = program?.trim();
	if program.is_empty() {
		return None;
	}
	let lower = program.to_lowercase();
	Some(if program == "11111111111111111111111111111111" {
		"System Program"
	} else if program.starts_with("TokenkegQfe") {
		"SPL Token"
	} else if program.starts_with("TokenzQd") {
		"Token-2022"
	} else if program.starts_with("AToken") {
		"Associated Token"
	} else if program.starts_with("ComputeBudget") {
		"Compute Budget"
	} else if program.starts_with("MemoSq4") {
		"Memo Program"
	} else if program.starts_with("JUP") || lower.contains("jup") {
		"Jupiter"
	} else if program.starts_with("6EF8rrecthR") || lower.contains("pump") {
		"Pump.fun"
	} else if program.starts_with("metaqbxx") {
		"Metaplex Metadata"
	} else if program.starts_with("whirLbM") {
		"Orca Whirlpool"
	} else if program.starts_with("9W959DqE") {
		"Raydium"
	} else {
		return None;
	})
}

/// `UNKNOWN_ACTION` as `Unknown Action`.
fn title_case(kind: &str) -> String {
	let text = kind.to_lowercase().replace('_', " ");
	let mut previous_word = false;
	text.chars()
		.map(|character| {
			let word = character.is_alphanumeric() || character == '_';
			let out = if word && !previous_word {
				character.to_uppercase().next().unwrap_or(character)
			} else {
				character
			};
			previous_word = word;
			out
		})
		.collect()
}

/// Describes `tx` from the wallet's side.
pub fn interpret(tx: &EnhancedTransaction, wallet: &str) -> Interpretation {
	if let Some(direct) = tx
		.description
		.as_deref()
		.map(str::trim)
		.filter(|text| !text.is_empty())
	{
		return Interpretation {
			description: direct.to_owned(),
			confidence: "high",
		};
	}
	let flow = wallet_flow(tx, wallet);
	let source = friendly_source(&tx.source);
	let mut labels: Vec<&'static str> = Vec::new();
	for program in &tx.instructions {
		if let Some(label) = friendly_program(program.as_deref())
			&& !labels.contains(&label)
		{
			labels.push(label);
		}
	}
	let normalized = tx.source.to_lowercase();
	let has_jupiter = normalized.contains("jup") || labels.contains(&"Jupiter");
	let has_raydium = normalized.contains("raydium") || labels.contains(&"Raydium");
	let has_orca = normalized.contains("orca") || labels.iter().any(|label| label.contains("Orca"));
	let has_pump = normalized.contains("pump") || labels.contains(&"Pump.fun");
	let has_marketplace = normalized.contains("magiceden") || normalized.contains("tensor");
	let has_swap = flow.token_in_count > 0 && flow.token_out_count > 0;
	let kind = tx.tx_type.to_lowercase();
	let mut confidence = "low";
	let action = if has_jupiter || has_raydium || has_orca || has_swap {
		confidence = "high";
		if has_jupiter {
			"Token swap on Jupiter".to_owned()
		} else if has_raydium {
			"Token swap on Raydium".to_owned()
		} else if has_orca {
			"Token swap on Orca".to_owned()
		} else {
			confidence = "medium";
			"Token swap".to_owned()
		}
	} else if has_pump {
		confidence = "high";
		"Trade on Pump.fun".to_owned()
	} else if has_marketplace {
		confidence = "high";
		let buy = flow.native_out_count > 0 && flow.native_in_count == 0 && flow.token_in_count > 0;
		let sell =
			flow.native_in_count > 0 && flow.native_out_count == 0 && flow.token_out_count > 0;
		if buy {
			format!("NFT purchase on {source}")
		} else if sell {
			format!("NFT sale on {source}")
		} else {
			format!("NFT activity on {source}")
		}
	} else if kind.contains("stake") {
		confidence = "medium";
		"Staking activity".to_owned()
	} else if kind.contains("liquidity") {
		confidence = "medium";
		"Liquidity position update".to_owned()
	} else if flow.token_out_count > 0 && flow.token_in_count == 0 && flow.native_in_count == 0 {
		confidence = "medium";
		"Token transfer sent".to_owned()
	} else if flow.token_in_count > 0 && flow.token_out_count == 0 && flow.native_out_count == 0 {
		confidence = "medium";
		"Token transfer received".to_owned()
	} else if flow.native_out_count > 0 && flow.native_in_count == 0 && flow.token_in_count == 0 {
		confidence = "medium";
		"SOL transfer sent".to_owned()
	} else if flow.native_in_count > 0 && flow.native_out_count == 0 && flow.token_out_count == 0 {
		confidence = "medium";
		"SOL transfer received".to_owned()
	} else {
		format!("{} via {source}", title_case(&tx.tx_type))
	};
	let short: Vec<&str> = labels.iter().take(2).copied().collect();
	let remaining = labels.len() - short.len();
	let programs = if short.is_empty() {
		String::new()
	} else if remaining > 0 {
		format!(" using {} +{remaining}", short.join(", "))
	} else {
		format!(" using {}", short.join(", "))
	};
	Interpretation {
		description: format!("{action}{}{programs}", flow_summary(&flow)),
		confidence,
	}
}
