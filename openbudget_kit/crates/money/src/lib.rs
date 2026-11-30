//! Exact client-side currency entry and display in signed 64-bit minor units.

use std::collections::BTreeMap;

/// A currency supported by the Flutter client.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Currency {
	pub code: &'static str,
	pub display_name: &'static str,
	pub symbol: &'static str,
	pub decimals: u8,
}

/// Supported currencies in the same order as the Flutter client. Data comes
/// from `openbudget_core/data/iso4217.json` and includes BTC.
pub static CURRENCIES: &[Currency] = &[
	Currency {
		code: "USD",
		display_name: "US Dollar",
		symbol: "$",
		decimals: 2,
	},
	Currency {
		code: "EUR",
		display_name: "Euro",
		symbol: "€",
		decimals: 2,
	},
	Currency {
		code: "GBP",
		display_name: "British Pound",
		symbol: "£",
		decimals: 2,
	},
	Currency {
		code: "JPY",
		display_name: "Japanese Yen",
		symbol: "¥",
		decimals: 0,
	},
	Currency {
		code: "NGN",
		display_name: "Nigerian Naira",
		symbol: "₦",
		decimals: 2,
	},
	Currency {
		code: "CAD",
		display_name: "Canadian Dollar",
		symbol: "CA$",
		decimals: 2,
	},
	Currency {
		code: "AUD",
		display_name: "Australian Dollar",
		symbol: "A$",
		decimals: 2,
	},
	Currency {
		code: "NZD",
		display_name: "New Zealand Dollar",
		symbol: "NZ$",
		decimals: 2,
	},
	Currency {
		code: "CHF",
		display_name: "Swiss Franc",
		symbol: "CHF ",
		decimals: 2,
	},
	Currency {
		code: "SEK",
		display_name: "Swedish Krona",
		symbol: "kr ",
		decimals: 2,
	},
	Currency {
		code: "NOK",
		display_name: "Norwegian Krone",
		symbol: "kr ",
		decimals: 2,
	},
	Currency {
		code: "DKK",
		display_name: "Danish Krone",
		symbol: "kr ",
		decimals: 2,
	},
	Currency {
		code: "PLN",
		display_name: "Polish Zloty",
		symbol: "zł ",
		decimals: 2,
	},
	Currency {
		code: "CNY",
		display_name: "Chinese Yuan",
		symbol: "CN¥",
		decimals: 2,
	},
	Currency {
		code: "HKD",
		display_name: "Hong Kong Dollar",
		symbol: "HK$",
		decimals: 2,
	},
	Currency {
		code: "SGD",
		display_name: "Singapore Dollar",
		symbol: "S$",
		decimals: 2,
	},
	Currency {
		code: "KRW",
		display_name: "South Korean Won",
		symbol: "₩",
		decimals: 0,
	},
	Currency {
		code: "INR",
		display_name: "Indian Rupee",
		symbol: "₹",
		decimals: 2,
	},
	Currency {
		code: "AED",
		display_name: "UAE Dirham",
		symbol: "AED ",
		decimals: 2,
	},
	Currency {
		code: "ZAR",
		display_name: "South African Rand",
		symbol: "R ",
		decimals: 2,
	},
	Currency {
		code: "KES",
		display_name: "Kenyan Shilling",
		symbol: "KSh ",
		decimals: 2,
	},
	Currency {
		code: "GHS",
		display_name: "Ghanaian Cedi",
		symbol: "GH₵",
		decimals: 2,
	},
	Currency {
		code: "BRL",
		display_name: "Brazilian Real",
		symbol: "R$",
		decimals: 2,
	},
	Currency {
		code: "MXN",
		display_name: "Mexican Peso",
		symbol: "MX$",
		decimals: 2,
	},
	Currency {
		code: "KWD",
		display_name: "Kuwaiti Dinar",
		symbol: "KWD ",
		decimals: 3,
	},
	Currency {
		code: "BHD",
		display_name: "Bahraini Dinar",
		symbol: "BHD ",
		decimals: 3,
	},
	Currency {
		code: "AFN",
		display_name: "Afghani",
		symbol: "AFN ",
		decimals: 2,
	},
	Currency {
		code: "ALL",
		display_name: "Lek",
		symbol: "ALL ",
		decimals: 2,
	},
	Currency {
		code: "AMD",
		display_name: "Armenian Dram",
		symbol: "AMD ",
		decimals: 2,
	},
	Currency {
		code: "AOA",
		display_name: "Kwanza",
		symbol: "AOA ",
		decimals: 2,
	},
	Currency {
		code: "ARS",
		display_name: "Argentine Peso",
		symbol: "ARS ",
		decimals: 2,
	},
	Currency {
		code: "AWG",
		display_name: "Aruban Florin",
		symbol: "AWG ",
		decimals: 2,
	},
	Currency {
		code: "AZN",
		display_name: "Azerbaijan Manat",
		symbol: "AZN ",
		decimals: 2,
	},
	Currency {
		code: "BAM",
		display_name: "Convertible Mark",
		symbol: "BAM ",
		decimals: 2,
	},
	Currency {
		code: "BBD",
		display_name: "Barbados Dollar",
		symbol: "BBD ",
		decimals: 2,
	},
	Currency {
		code: "BDT",
		display_name: "Taka",
		symbol: "BDT ",
		decimals: 2,
	},
	Currency {
		code: "BIF",
		display_name: "Burundi Franc",
		symbol: "BIF ",
		decimals: 0,
	},
	Currency {
		code: "BMD",
		display_name: "Bermudian Dollar",
		symbol: "BMD ",
		decimals: 2,
	},
	Currency {
		code: "BND",
		display_name: "Brunei Dollar",
		symbol: "BND ",
		decimals: 2,
	},
	Currency {
		code: "BOB",
		display_name: "Boliviano",
		symbol: "BOB ",
		decimals: 2,
	},
	Currency {
		code: "BOV",
		display_name: "Mvdol",
		symbol: "BOV ",
		decimals: 2,
	},
	Currency {
		code: "BSD",
		display_name: "Bahamian Dollar",
		symbol: "BSD ",
		decimals: 2,
	},
	Currency {
		code: "BTN",
		display_name: "Ngultrum",
		symbol: "BTN ",
		decimals: 2,
	},
	Currency {
		code: "BWP",
		display_name: "Pula",
		symbol: "BWP ",
		decimals: 2,
	},
	Currency {
		code: "BYN",
		display_name: "Belarusian Ruble",
		symbol: "BYN ",
		decimals: 2,
	},
	Currency {
		code: "BZD",
		display_name: "Belize Dollar",
		symbol: "BZD ",
		decimals: 2,
	},
	Currency {
		code: "CDF",
		display_name: "Congolese Franc",
		symbol: "CDF ",
		decimals: 2,
	},
	Currency {
		code: "CHE",
		display_name: "WIR Euro",
		symbol: "CHE ",
		decimals: 2,
	},
	Currency {
		code: "CHW",
		display_name: "WIR Franc",
		symbol: "CHW ",
		decimals: 2,
	},
	Currency {
		code: "CLF",
		display_name: "Unidad de Fomento",
		symbol: "CLF ",
		decimals: 4,
	},
	Currency {
		code: "CLP",
		display_name: "Chilean Peso",
		symbol: "CLP ",
		decimals: 0,
	},
	Currency {
		code: "COP",
		display_name: "Colombian Peso",
		symbol: "COP ",
		decimals: 2,
	},
	Currency {
		code: "COU",
		display_name: "Unidad de Valor Real",
		symbol: "COU ",
		decimals: 2,
	},
	Currency {
		code: "CRC",
		display_name: "Costa Rican Colon",
		symbol: "CRC ",
		decimals: 2,
	},
	Currency {
		code: "CUP",
		display_name: "Cuban Peso",
		symbol: "CUP ",
		decimals: 2,
	},
	Currency {
		code: "CVE",
		display_name: "Cabo Verde Escudo",
		symbol: "CVE ",
		decimals: 2,
	},
	Currency {
		code: "CZK",
		display_name: "Czech Koruna",
		symbol: "CZK ",
		decimals: 2,
	},
	Currency {
		code: "DJF",
		display_name: "Djibouti Franc",
		symbol: "DJF ",
		decimals: 0,
	},
	Currency {
		code: "DOP",
		display_name: "Dominican Peso",
		symbol: "DOP ",
		decimals: 2,
	},
	Currency {
		code: "DZD",
		display_name: "Algerian Dinar",
		symbol: "DZD ",
		decimals: 2,
	},
	Currency {
		code: "EGP",
		display_name: "Egyptian Pound",
		symbol: "EGP ",
		decimals: 2,
	},
	Currency {
		code: "ERN",
		display_name: "Nakfa",
		symbol: "ERN ",
		decimals: 2,
	},
	Currency {
		code: "ETB",
		display_name: "Ethiopian Birr",
		symbol: "ETB ",
		decimals: 2,
	},
	Currency {
		code: "FJD",
		display_name: "Fiji Dollar",
		symbol: "FJD ",
		decimals: 2,
	},
	Currency {
		code: "FKP",
		display_name: "Falkland Islands Pound",
		symbol: "FKP ",
		decimals: 2,
	},
	Currency {
		code: "GEL",
		display_name: "Lari",
		symbol: "GEL ",
		decimals: 2,
	},
	Currency {
		code: "GIP",
		display_name: "Gibraltar Pound",
		symbol: "GIP ",
		decimals: 2,
	},
	Currency {
		code: "GMD",
		display_name: "Dalasi",
		symbol: "GMD ",
		decimals: 2,
	},
	Currency {
		code: "GNF",
		display_name: "Guinean Franc",
		symbol: "GNF ",
		decimals: 0,
	},
	Currency {
		code: "GTQ",
		display_name: "Quetzal",
		symbol: "GTQ ",
		decimals: 2,
	},
	Currency {
		code: "GYD",
		display_name: "Guyana Dollar",
		symbol: "GYD ",
		decimals: 2,
	},
	Currency {
		code: "HNL",
		display_name: "Lempira",
		symbol: "HNL ",
		decimals: 2,
	},
	Currency {
		code: "HTG",
		display_name: "Gourde",
		symbol: "HTG ",
		decimals: 2,
	},
	Currency {
		code: "HUF",
		display_name: "Forint",
		symbol: "HUF ",
		decimals: 2,
	},
	Currency {
		code: "IDR",
		display_name: "Rupiah",
		symbol: "IDR ",
		decimals: 2,
	},
	Currency {
		code: "ILS",
		display_name: "New Israeli Sheqel",
		symbol: "₪",
		decimals: 2,
	},
	Currency {
		code: "IQD",
		display_name: "Iraqi Dinar",
		symbol: "IQD ",
		decimals: 3,
	},
	Currency {
		code: "IRR",
		display_name: "Iranian Rial",
		symbol: "IRR ",
		decimals: 2,
	},
	Currency {
		code: "ISK",
		display_name: "Iceland Krona",
		symbol: "ISK ",
		decimals: 0,
	},
	Currency {
		code: "JMD",
		display_name: "Jamaican Dollar",
		symbol: "JMD ",
		decimals: 2,
	},
	Currency {
		code: "JOD",
		display_name: "Jordanian Dinar",
		symbol: "JOD ",
		decimals: 3,
	},
	Currency {
		code: "KGS",
		display_name: "Som",
		symbol: "KGS ",
		decimals: 2,
	},
	Currency {
		code: "KHR",
		display_name: "Riel",
		symbol: "KHR ",
		decimals: 2,
	},
	Currency {
		code: "KMF",
		display_name: "Comorian Franc",
		symbol: "KMF ",
		decimals: 0,
	},
	Currency {
		code: "KPW",
		display_name: "North Korean Won",
		symbol: "KPW ",
		decimals: 2,
	},
	Currency {
		code: "KYD",
		display_name: "Cayman Islands Dollar",
		symbol: "KYD ",
		decimals: 2,
	},
	Currency {
		code: "KZT",
		display_name: "Tenge",
		symbol: "KZT ",
		decimals: 2,
	},
	Currency {
		code: "LAK",
		display_name: "Lao Kip",
		symbol: "LAK ",
		decimals: 2,
	},
	Currency {
		code: "LBP",
		display_name: "Lebanese Pound",
		symbol: "LBP ",
		decimals: 2,
	},
	Currency {
		code: "LKR",
		display_name: "Sri Lanka Rupee",
		symbol: "LKR ",
		decimals: 2,
	},
	Currency {
		code: "LRD",
		display_name: "Liberian Dollar",
		symbol: "LRD ",
		decimals: 2,
	},
	Currency {
		code: "LSL",
		display_name: "Loti",
		symbol: "LSL ",
		decimals: 2,
	},
	Currency {
		code: "LYD",
		display_name: "Libyan Dinar",
		symbol: "LYD ",
		decimals: 3,
	},
	Currency {
		code: "MAD",
		display_name: "Moroccan Dirham",
		symbol: "MAD ",
		decimals: 2,
	},
	Currency {
		code: "MDL",
		display_name: "Moldovan Leu",
		symbol: "MDL ",
		decimals: 2,
	},
	Currency {
		code: "MGA",
		display_name: "Malagasy Ariary",
		symbol: "MGA ",
		decimals: 2,
	},
	Currency {
		code: "MKD",
		display_name: "Denar",
		symbol: "MKD ",
		decimals: 2,
	},
	Currency {
		code: "MMK",
		display_name: "Kyat",
		symbol: "MMK ",
		decimals: 2,
	},
	Currency {
		code: "MNT",
		display_name: "Tugrik",
		symbol: "MNT ",
		decimals: 2,
	},
	Currency {
		code: "MOP",
		display_name: "Pataca",
		symbol: "MOP ",
		decimals: 2,
	},
	Currency {
		code: "MRU",
		display_name: "Ouguiya",
		symbol: "MRU ",
		decimals: 2,
	},
	Currency {
		code: "MUR",
		display_name: "Mauritius Rupee",
		symbol: "MUR ",
		decimals: 2,
	},
	Currency {
		code: "MVR",
		display_name: "Rufiyaa",
		symbol: "MVR ",
		decimals: 2,
	},
	Currency {
		code: "MWK",
		display_name: "Malawi Kwacha",
		symbol: "MWK ",
		decimals: 2,
	},
	Currency {
		code: "MXV",
		display_name: "Mexican Unidad de Inversion (UDI)",
		symbol: "MXV ",
		decimals: 2,
	},
	Currency {
		code: "MYR",
		display_name: "Malaysian Ringgit",
		symbol: "MYR ",
		decimals: 2,
	},
	Currency {
		code: "MZN",
		display_name: "Mozambique Metical",
		symbol: "MZN ",
		decimals: 2,
	},
	Currency {
		code: "NAD",
		display_name: "Namibia Dollar",
		symbol: "NAD ",
		decimals: 2,
	},
	Currency {
		code: "NIO",
		display_name: "Cordoba Oro",
		symbol: "NIO ",
		decimals: 2,
	},
	Currency {
		code: "NPR",
		display_name: "Nepalese Rupee",
		symbol: "NPR ",
		decimals: 2,
	},
	Currency {
		code: "OMR",
		display_name: "Rial Omani",
		symbol: "OMR ",
		decimals: 3,
	},
	Currency {
		code: "PAB",
		display_name: "Balboa",
		symbol: "PAB ",
		decimals: 2,
	},
	Currency {
		code: "PEN",
		display_name: "Sol",
		symbol: "PEN ",
		decimals: 2,
	},
	Currency {
		code: "PGK",
		display_name: "Kina",
		symbol: "PGK ",
		decimals: 2,
	},
	Currency {
		code: "PHP",
		display_name: "Philippine Peso",
		symbol: "₱",
		decimals: 2,
	},
	Currency {
		code: "PKR",
		display_name: "Pakistan Rupee",
		symbol: "PKR ",
		decimals: 2,
	},
	Currency {
		code: "PYG",
		display_name: "Guarani",
		symbol: "PYG ",
		decimals: 0,
	},
	Currency {
		code: "QAR",
		display_name: "Qatari Rial",
		symbol: "QAR ",
		decimals: 2,
	},
	Currency {
		code: "RON",
		display_name: "Romanian Leu",
		symbol: "RON ",
		decimals: 2,
	},
	Currency {
		code: "RSD",
		display_name: "Serbian Dinar",
		symbol: "RSD ",
		decimals: 2,
	},
	Currency {
		code: "RUB",
		display_name: "Russian Ruble",
		symbol: "RUB ",
		decimals: 2,
	},
	Currency {
		code: "RWF",
		display_name: "Rwanda Franc",
		symbol: "RWF ",
		decimals: 0,
	},
	Currency {
		code: "SAR",
		display_name: "Saudi Riyal",
		symbol: "SAR ",
		decimals: 2,
	},
	Currency {
		code: "SBD",
		display_name: "Solomon Islands Dollar",
		symbol: "SBD ",
		decimals: 2,
	},
	Currency {
		code: "SCR",
		display_name: "Seychelles Rupee",
		symbol: "SCR ",
		decimals: 2,
	},
	Currency {
		code: "SDG",
		display_name: "Sudanese Pound",
		symbol: "SDG ",
		decimals: 2,
	},
	Currency {
		code: "SHP",
		display_name: "Saint Helena Pound",
		symbol: "SHP ",
		decimals: 2,
	},
	Currency {
		code: "SLE",
		display_name: "Leone",
		symbol: "SLE ",
		decimals: 2,
	},
	Currency {
		code: "SOS",
		display_name: "Somali Shilling",
		symbol: "SOS ",
		decimals: 2,
	},
	Currency {
		code: "SRD",
		display_name: "Surinam Dollar",
		symbol: "SRD ",
		decimals: 2,
	},
	Currency {
		code: "SSP",
		display_name: "South Sudanese Pound",
		symbol: "SSP ",
		decimals: 2,
	},
	Currency {
		code: "STN",
		display_name: "Dobra",
		symbol: "STN ",
		decimals: 2,
	},
	Currency {
		code: "SVC",
		display_name: "El Salvador Colon",
		symbol: "SVC ",
		decimals: 2,
	},
	Currency {
		code: "SYP",
		display_name: "Syrian Pound",
		symbol: "SYP ",
		decimals: 2,
	},
	Currency {
		code: "SZL",
		display_name: "Lilangeni",
		symbol: "SZL ",
		decimals: 2,
	},
	Currency {
		code: "THB",
		display_name: "Baht",
		symbol: "THB ",
		decimals: 2,
	},
	Currency {
		code: "TJS",
		display_name: "Somoni",
		symbol: "TJS ",
		decimals: 2,
	},
	Currency {
		code: "TMT",
		display_name: "Turkmenistan New Manat",
		symbol: "TMT ",
		decimals: 2,
	},
	Currency {
		code: "TND",
		display_name: "Tunisian Dinar",
		symbol: "TND ",
		decimals: 3,
	},
	Currency {
		code: "TOP",
		display_name: "Pa’anga",
		symbol: "TOP ",
		decimals: 2,
	},
	Currency {
		code: "TRY",
		display_name: "Turkish Lira",
		symbol: "TRY ",
		decimals: 2,
	},
	Currency {
		code: "TTD",
		display_name: "Trinidad and Tobago Dollar",
		symbol: "TTD ",
		decimals: 2,
	},
	Currency {
		code: "TWD",
		display_name: "New Taiwan Dollar",
		symbol: "NT$",
		decimals: 2,
	},
	Currency {
		code: "TZS",
		display_name: "Tanzanian Shilling",
		symbol: "TZS ",
		decimals: 2,
	},
	Currency {
		code: "UAH",
		display_name: "Hryvnia",
		symbol: "UAH ",
		decimals: 2,
	},
	Currency {
		code: "UGX",
		display_name: "Uganda Shilling",
		symbol: "UGX ",
		decimals: 0,
	},
	Currency {
		code: "USN",
		display_name: "US Dollar (Next day)",
		symbol: "USN ",
		decimals: 2,
	},
	Currency {
		code: "UYI",
		display_name: "Uruguay Peso en Unidades Indexadas (UI)",
		symbol: "UYI ",
		decimals: 0,
	},
	Currency {
		code: "UYU",
		display_name: "Peso Uruguayo",
		symbol: "UYU ",
		decimals: 2,
	},
	Currency {
		code: "UYW",
		display_name: "Unidad Previsional",
		symbol: "UYW ",
		decimals: 4,
	},
	Currency {
		code: "UZS",
		display_name: "Uzbekistan Sum",
		symbol: "UZS ",
		decimals: 2,
	},
	Currency {
		code: "VED",
		display_name: "Bolívar Soberano",
		symbol: "VED ",
		decimals: 2,
	},
	Currency {
		code: "VES",
		display_name: "Bolívar Soberano",
		symbol: "VES ",
		decimals: 2,
	},
	Currency {
		code: "VND",
		display_name: "Dong",
		symbol: "₫",
		decimals: 0,
	},
	Currency {
		code: "VUV",
		display_name: "Vatu",
		symbol: "VUV ",
		decimals: 0,
	},
	Currency {
		code: "WST",
		display_name: "Tala",
		symbol: "WST ",
		decimals: 2,
	},
	Currency {
		code: "XAD",
		display_name: "Arab Accounting Dinar",
		symbol: "XAD ",
		decimals: 2,
	},
	Currency {
		code: "XAF",
		display_name: "CFA Franc BEAC",
		symbol: "FCFA",
		decimals: 0,
	},
	Currency {
		code: "XCD",
		display_name: "East Caribbean Dollar",
		symbol: "EC$",
		decimals: 2,
	},
	Currency {
		code: "XCG",
		display_name: "Caribbean Guilder",
		symbol: "Cg.",
		decimals: 2,
	},
	Currency {
		code: "XOF",
		display_name: "CFA Franc BCEAO",
		symbol: "F CFA",
		decimals: 0,
	},
	Currency {
		code: "XPF",
		display_name: "CFP Franc",
		symbol: "CFPF",
		decimals: 0,
	},
	Currency {
		code: "YER",
		display_name: "Yemeni Rial",
		symbol: "YER ",
		decimals: 2,
	},
	Currency {
		code: "ZMW",
		display_name: "Zambian Kwacha",
		symbol: "ZMW ",
		decimals: 2,
	},
	Currency {
		code: "ZWG",
		display_name: "Zimbabwe Gold",
		symbol: "ZWG ",
		decimals: 2,
	},
	Currency {
		code: "BTC",
		display_name: "Bitcoin",
		symbol: "₿",
		decimals: 8,
	},
];

/// Trim and uppercase a raw currency code, retaining unsupported codes.
pub fn normalize_currency_code(code: &str) -> String {
	code.trim().to_uppercase()
}

/// Find a supported currency after normalizing its code.
pub fn currency_for_code(code: &str) -> Option<&'static Currency> {
	let code = normalize_currency_code(code);
	CURRENCIES.iter().find(|currency| currency.code == code)
}

/// Return a currency's precision, or two decimals for an unknown code.
pub fn currency_decimals_for_code(code: &str) -> u8 {
	currency_for_code(code).map_or(2, |currency| currency.decimals)
}

/// Return a currency's symbol, or the normalized code when unsupported.
pub fn currency_symbol_for_code(code: &str) -> String {
	currency_for_code(code).map_or_else(|| normalize_currency_code(code), |c| c.symbol.to_owned())
}

/// Parse exact typed money into signed minor units. Commas and ASCII spaces
/// are ignored, as in the client. Overflow and excess precision are rejected.
pub fn parse_money_input(text: &str, decimals: u8, allow_negative: bool) -> Option<i64> {
	let text = text.trim();
	let (negative, text) = match text.strip_prefix('-') {
		Some(rest) if allow_negative => (true, rest.trim()),
		Some(_) => return None,
		None => (false, text),
	};
	let cleaned: String = text.chars().filter(|c| *c != ',' && *c != ' ').collect();
	let (whole, fraction) = cleaned.split_once('.').unwrap_or((&cleaned, ""));
	if (whole.is_empty() && fraction.is_empty())
		|| !whole.bytes().all(|c| c.is_ascii_digit())
		|| !fraction.bytes().all(|c| c.is_ascii_digit())
		|| fraction.len() > usize::from(decimals)
	{
		return None;
	}
	let mut magnitude = 0u64;
	for digit in whole.bytes().chain(fraction.bytes()) {
		magnitude = magnitude
			.checked_mul(10)?
			.checked_add(u64::from(digit - b'0'))?;
	}
	for _ in fraction.len()..usize::from(decimals) {
		magnitude = magnitude.checked_mul(10)?;
	}
	if negative {
		if magnitude == (i64::MAX as u64) + 1 {
			Some(i64::MIN)
		} else {
			i64::try_from(magnitude).ok().map(|value| -value)
		}
	} else {
		i64::try_from(magnitude).ok()
	}
}

/// Parse a non-negative plain amount into minor units.
pub fn parse_minor_units(text: &str, decimals: u8) -> Option<i64> {
	parse_money_input(text, decimals, false)
}

/// Return the supplied validation message for invalid nonempty input.
pub fn money_input_error<'a>(
	text: &str,
	decimals: u8,
	allow_negative: bool,
	message: &'a str,
) -> Option<&'a str> {
	if text.trim().is_empty() || parse_money_input(text, decimals, allow_negative).is_some() {
		None
	} else {
		Some(message)
	}
}

fn format_amount(minor: i64, decimals: u8, grouping: bool) -> String {
	let digits = minor.unsigned_abs().to_string();
	let precision = usize::from(decimals);
	let padded = format!("{:0>width$}", digits, width = precision + 1);
	let split = padded.len() - precision;
	let whole = &padded[..split];
	let mut output = String::new();
	if minor < 0 {
		output.push('-');
	}
	for (index, digit) in whole.bytes().enumerate() {
		if grouping && index > 0 && (whole.len() - index) % 3 == 0 {
			output.push(',');
		}
		output.push(char::from(digit));
	}
	if precision > 0 {
		output.push('.');
		output.push_str(&padded[split..]);
	}
	output
}

/// Format minor units for editing, without a symbol or grouping.
pub fn format_minor_units(minor: i64, decimals: u8) -> String {
	format_amount(minor, decimals, false)
}

/// Format a supported currency with its symbol and grouping.
pub fn format_minor(minor: i64, currency: &Currency) -> String {
	let amount = format_amount(minor, currency.decimals, true);
	match amount.strip_prefix('-') {
		Some(unsigned) => format!("-{}{unsigned}", currency.symbol),
		None => format!("{}{amount}", currency.symbol),
	}
}

/// Format a grouped, two-decimal amount without a currency symbol.
pub fn format_plain_minor(minor: i64) -> String {
	format_amount(minor, 2, true)
}

/// Format a code, retaining unsupported codes rather than substituting USD.
pub fn format_minor_for_code(minor: i64, code: &str) -> String {
	if let Some(currency) = currency_for_code(code) {
		return format_minor(minor, currency);
	}
	let code = normalize_currency_code(code);
	let amount = format_plain_minor(minor);
	if code.is_empty() {
		amount
	} else {
		format!("{code} {amount}")
	}
}

/// Aggregate signed minor units by normalized code. Returns `None` on overflow.
pub fn aggregate_minor_by_currency<'a>(
	items: impl IntoIterator<Item = (&'a str, i64)>,
) -> Option<BTreeMap<String, i64>> {
	let mut totals = BTreeMap::<String, i64>::new();
	for (code, amount) in items {
		let total = totals.entry(normalize_currency_code(code)).or_default();
		*total = total.checked_add(amount)?;
	}
	Some(totals)
}

/// Format sorted currency totals, optionally prefixing supported codes.
pub fn format_currency_breakdown(
	totals: &BTreeMap<String, i64>,
	include_currency_code: bool,
	separator: &str,
) -> String {
	totals
		.iter()
		.map(|(code, minor)| {
			let amount = format_minor_for_code(*minor, code);
			if include_currency_code && !code.is_empty() && currency_for_code(code).is_some() {
				format!("{code} {amount}")
			} else {
				amount
			}
		})
		.collect::<Vec<_>>()
		.join(separator)
}
