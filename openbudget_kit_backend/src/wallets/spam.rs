//! Pure, stateless spam and scam classifier for wallet holdings. A port of
//! `wallet_spam_classifier.dart`.
//!
//! A holding the classifier suspects is kept but left out of the wallet's
//! value until the person allows it.

use super::network::Network;
use super::network::catalog_asset;

/// Words scam tokens use to lure a click.
pub const BAIT_WORDS: [&str; 15] = [
	"airdrop", "bonus", "claim", "free", "gift", "giveaway", "mint", "official", "prize", "reward",
	"support", "verify", "visit", "voucher", "winner",
];

/// Tickers scam tokens copy.
pub const IMPERSONATED_SYMBOLS: [&str; 13] = [
	"AVAX", "BNB", "BTC", "DAI", "ETH", "POL", "SOL", "TRX", "USDC", "USDT", "WBTC", "WETH", "XRP",
];

/// Spam verdict names as stored.
pub const CLEAN: &str = "clean";
pub const SUSPECTED: &str = "suspected";
pub const HIDDEN_BY_USER: &str = "hiddenByUser";
pub const ALLOWED_BY_USER: &str = "allowedByUser";

fn homoglyph(character: char) -> Option<char> {
	Some(match character as u32 {
		0x0430 | 0x03b1 => 'a',
		0x0435 | 0x03b5 => 'e',
		0x043e | 0x03bf => 'o',
		0x0440 | 0x03c1 => 'p',
		0x0441 => 'c',
		0x0445 | 0x03c7 => 'x',
		0x0443 => 'y',
		0x0456 | 0x03b9 => 'i',
		0x0458 => 'j',
		0x0455 => 's',
		0x0405 => 'S',
		0x0410 | 0x0391 => 'A',
		0x0412 | 0x0392 => 'B',
		0x0415 | 0x0395 => 'E',
		0x041a | 0x039a => 'K',
		0x041c | 0x039c => 'M',
		0x041d | 0x0397 => 'H',
		0x041e | 0x039f => 'O',
		0x0420 | 0x03a1 => 'P',
		0x0421 => 'C',
		0x0422 | 0x03a4 => 'T',
		0x0425 | 0x03a7 => 'X',
		0x03b2 => 'b',
		0x03bd => 'v',
		0x03bc => 'm',
		0x03ba => 'k',
		0x03c4 => 't',
		0x03b7 => 'n',
		0x03c9 => 'w',
		0x0396 => 'Z',
		0x0399 => 'I',
		0x039d => 'N',
		_ => return None,
	})
}

/// Replaces Cyrillic and Greek look-alikes with their Latin letters.
pub fn fold_look_alikes(value: &str) -> String {
	value
		.chars()
		.map(|character| homoglyph(character).unwrap_or(character))
		.collect()
}

fn has_invisible_character(value: &str) -> bool {
	value.chars().any(|character| {
		matches!(character as u32, 0x200b..=0x200f | 0x202a..=0x202e | 0x2060 | 0xfeff | 0x00ad)
	})
}

fn looks_like_url_or_domain(value: &str) -> bool {
	let lower = value.to_lowercase();
	if lower.contains("http://") || lower.contains("https://") || lower.contains("www.") {
		return true;
	}
	// `\.[a-z]{2,}`
	let bytes = lower.as_bytes();
	bytes.iter().enumerate().any(|(index, byte)| {
		*byte == b'.'
			&& bytes.get(index + 1).is_some_and(u8::is_ascii_lowercase)
			&& bytes.get(index + 2).is_some_and(u8::is_ascii_lowercase)
	})
}

fn contains_bait_word(value: &str) -> bool {
	let folded = fold_look_alikes(value).to_lowercase();
	BAIT_WORDS.iter().any(|word| folded.contains(word))
}

/// Text that is bait: invisible characters, look-alikes, a link or a lure.
pub fn is_bait_text(value: Option<&str>) -> bool {
	let Some(value) = value.filter(|value| !value.is_empty()) else {
		return false;
	};
	has_invisible_character(value)
		|| fold_look_alikes(value) != value
		|| looks_like_url_or_domain(value)
		|| contains_bait_word(value)
}

fn is_canonical_asset(network: Network, asset_id: &str, symbol: Option<&str>) -> bool {
	if asset_id == "native" {
		return true;
	}
	let folded = symbol.map(|symbol| fold_look_alikes(symbol).to_uppercase());
	catalog_asset(network, asset_id).is_some_and(|asset| {
		folded
			.as_deref()
			.is_none_or(|folded| asset.symbol.to_uppercase() == folded)
	})
}

/// What the classifier reads about one holding.
#[derive(Clone, Debug, Default)]
pub struct SpamInput<'a> {
	pub network: Option<Network>,
	pub asset_id: &'a str,
	pub symbol: Option<&'a str>,
	pub name: Option<&'a str>,
	/// The stored price source name (`coingecko`, `defillama`, ...).
	pub price_source: Option<&'a str>,
	pub value_minor: Option<i64>,
	pub wallet_total_value_minor: Option<i64>,
	pub is_native: bool,
	pub provider_spam_flag: bool,
}

/// `clean` or `suspected`.
pub fn classify(input: &SpamInput<'_>) -> &'static str {
	let network = input.network.unwrap_or(Network::EthereumMainnet);
	let asset_id = input.asset_id;
	if input.is_native || asset_id == "native" {
		return CLEAN;
	}
	let bait = is_bait_text(input.name) || is_bait_text(input.symbol);
	if is_canonical_asset(network, asset_id, input.symbol) && !bait {
		return CLEAN;
	}
	if bait {
		return SUSPECTED;
	}
	let folded = fold_look_alikes(input.symbol.unwrap_or("")).to_uppercase();
	if IMPERSONATED_SYMBOLS.contains(&folded.as_str()) {
		let entry = network.entry();
		let canonical: Vec<&str> = std::iter::once(&entry.native)
			.chain(entry.tokens.iter())
			.filter(|asset| asset.symbol.to_uppercase() == folded)
			.map(|asset| asset.asset_id)
			.collect();
		if canonical.is_empty() || !canonical.contains(&asset_id) {
			return SUSPECTED;
		}
	}
	if input.provider_spam_flag {
		return SUSPECTED;
	}
	let non_coingecko = input
		.price_source
		.is_some_and(|source| source != "coingecko");
	if let (true, Some(value), Some(total)) = (
		non_coingecko,
		input.value_minor,
		input.wallet_total_value_minor,
	) && value > 100_000
		&& total > 0
		&& value.saturating_mul(2) > total
	{
		return SUSPECTED;
	}
	CLEAN
}
