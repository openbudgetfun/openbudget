//! Financial institution catalogue seeding and location-ranked discovery.
//!
//! Ported from the earlier server's institution service: the static catalogue is
//! seeded idempotently into `institution` / `institution_location`, then the
//! catalog is ranked by location popularity, digital-first status, and name.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::hash_map::Entry;

use axum::response::Response;
use openbudget_db::Db;
use openbudget_db::Id;
use openbudget_db::Institution;
use openbudget_db::InstitutionLocation;
use openbudget_db::NewInstitution;
use openbudget_db::NewInstitutionLocation;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;

const EUROPE_LOCATION_CODES: &[&str] = &[
	"AT", "BE", "BG", "CH", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GB", "GR", "HR", "HU",
	"IE", "IS", "IT", "LT", "LU", "LV", "MT", "NL", "NO", "PL", "PT", "RO", "SE", "SI", "SK", "EU",
];

/// The original server seeded only the first 100 entries in the catalogue.
const SEED_LIMIT: usize = 100;

/// One static catalogue entry for a financial institution.
pub struct SeedInstitution {
	pub slug: &'static str,
	pub name: &'static str,
	pub website: &'static str,
	pub locations: &'static [&'static str],
	pub is_digital_bank: bool,
	pub plaid_institution_id: Option<&'static str>,
	pub popular_ranks: &'static [(&'static str, i32)],
}

/// Full institution catalogue copied from the earlier server's seed file.
pub const INSTITUTION_CATALOG: &[SeedInstitution] = &[
	SeedInstitution {
		slug: "jpmorgan-chase",
		name: "JPMorgan Chase",
		website: "chase.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: Some("ins_56"),
		popular_ranks: &[("US", 1), ("GLOBAL", 20)],
	},
	SeedInstitution {
		slug: "bank-of-america",
		name: "Bank of America",
		website: "bankofamerica.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: Some("ins_3"),
		popular_ranks: &[("US", 2)],
	},
	SeedInstitution {
		slug: "wells-fargo",
		name: "Wells Fargo",
		website: "wellsfargo.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: Some("ins_127287"),
		popular_ranks: &[("US", 3)],
	},
	SeedInstitution {
		slug: "citi",
		name: "Citi",
		website: "citi.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: Some("ins_10"),
		popular_ranks: &[("US", 4)],
	},
	SeedInstitution {
		slug: "capital-one",
		name: "Capital One",
		website: "capitalone.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: Some("ins_128026"),
		popular_ranks: &[("US", 5)],
	},
	SeedInstitution {
		slug: "american-express",
		name: "American Express",
		website: "americanexpress.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: Some("ins_109508"),
		popular_ranks: &[("US", 6)],
	},
	SeedInstitution {
		slug: "us-bank",
		name: "U.S. Bank",
		website: "usbank.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("US", 7)],
	},
	SeedInstitution {
		slug: "pnc-bank",
		name: "PNC Bank",
		website: "pnc.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("US", 8)],
	},
	SeedInstitution {
		slug: "truist",
		name: "Truist",
		website: "truist.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("US", 9)],
	},
	SeedInstitution {
		slug: "td-bank-us",
		name: "TD Bank (US)",
		website: "td.com",
		locations: &["US", "CA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("US", 10)],
	},
	SeedInstitution {
		slug: "discover-bank",
		name: "Discover Bank",
		website: "discover.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "ally-bank",
		name: "Ally Bank",
		website: "ally.com",
		locations: &["US"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "rbc",
		name: "RBC Royal Bank",
		website: "rbcroyalbank.com",
		locations: &["CA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CA", 1)],
	},
	SeedInstitution {
		slug: "scotiabank",
		name: "Scotiabank",
		website: "scotiabank.com",
		locations: &["CA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CA", 2)],
	},
	SeedInstitution {
		slug: "bmo",
		name: "BMO",
		website: "bmo.com",
		locations: &["CA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CA", 3)],
	},
	SeedInstitution {
		slug: "cibc",
		name: "CIBC",
		website: "cibc.com",
		locations: &["CA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CA", 4)],
	},
	SeedInstitution {
		slug: "national-bank-of-canada",
		name: "National Bank of Canada",
		website: "nbc.ca",
		locations: &["CA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CA", 5)],
	},
	SeedInstitution {
		slug: "hsbc",
		name: "HSBC",
		website: "hsbc.com",
		locations: &["GB", "EU", "HK", "SG", "AE"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 8), ("EU", 10)],
	},
	SeedInstitution {
		slug: "barclays",
		name: "Barclays",
		website: "barclays.co.uk",
		locations: &["GB", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 7)],
	},
	SeedInstitution {
		slug: "lloyds-bank",
		name: "Lloyds Bank",
		website: "lloydsbank.com",
		locations: &["GB"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 5)],
	},
	SeedInstitution {
		slug: "natwest",
		name: "NatWest",
		website: "natwest.com",
		locations: &["GB"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 6)],
	},
	SeedInstitution {
		slug: "santander-uk",
		name: "Santander UK",
		website: "santander.co.uk",
		locations: &["GB"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 9)],
	},
	SeedInstitution {
		slug: "monzo",
		name: "Monzo",
		website: "monzo.com",
		locations: &["GB", "EU"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 1), ("EU", 1)],
	},
	SeedInstitution {
		slug: "revolut",
		name: "Revolut",
		website: "revolut.com",
		locations: &["GB", "EU"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 2), ("EU", 2)],
	},
	SeedInstitution {
		slug: "wise",
		name: "Wise",
		website: "wise.com",
		locations: &["GB", "EU", "US", "SG", "AU"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 3), ("EU", 3)],
	},
	SeedInstitution {
		slug: "starling-bank",
		name: "Starling Bank",
		website: "starlingbank.com",
		locations: &["GB"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[("GB", 4), ("EU", 4)],
	},
	SeedInstitution {
		slug: "n26",
		name: "N26",
		website: "n26.com",
		locations: &["DE", "EU"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[("EU", 5)],
	},
	SeedInstitution {
		slug: "bunq",
		name: "bunq",
		website: "bunq.com",
		locations: &["NL", "EU"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[("EU", 6)],
	},
	SeedInstitution {
		slug: "ing",
		name: "ING",
		website: "ing.com",
		locations: &["NL", "BE", "DE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("EU", 7)],
	},
	SeedInstitution {
		slug: "bnp-paribas",
		name: "BNP Paribas",
		website: "bnpparibas.com",
		locations: &["FR", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("EU", 8)],
	},
	SeedInstitution {
		slug: "societe-generale",
		name: "Societe Generale",
		website: "societegenerale.com",
		locations: &["FR", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "credit-agricole",
		name: "Credit Agricole",
		website: "credit-agricole.com",
		locations: &["FR", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "deutsche-bank",
		name: "Deutsche Bank",
		website: "db.com",
		locations: &["DE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("EU", 9)],
	},
	SeedInstitution {
		slug: "commerzbank",
		name: "Commerzbank",
		website: "commerzbank.com",
		locations: &["DE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "unicredit",
		name: "UniCredit",
		website: "unicreditgroup.eu",
		locations: &["IT", "DE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "intesa-sanpaolo",
		name: "Intesa Sanpaolo",
		website: "intesasanpaolo.com",
		locations: &["IT", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "banco-santander",
		name: "Banco Santander",
		website: "santander.com",
		locations: &["ES", "PT", "EU", "MX", "BR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "bbva",
		name: "BBVA",
		website: "bbva.com",
		locations: &["ES", "EU", "MX", "AR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "caixabank",
		name: "CaixaBank",
		website: "caixabank.com",
		locations: &["ES", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "abn-amro",
		name: "ABN AMRO",
		website: "abnamro.com",
		locations: &["NL", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "rabobank",
		name: "Rabobank",
		website: "rabobank.com",
		locations: &["NL", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "nordea",
		name: "Nordea",
		website: "nordea.com",
		locations: &["SE", "FI", "NO", "DK", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "seb",
		name: "SEB",
		website: "sebgroup.com",
		locations: &["SE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "swedbank",
		name: "Swedbank",
		website: "swedbank.se",
		locations: &["SE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "danske-bank",
		name: "Danske Bank",
		website: "danskebank.com",
		locations: &["DK", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "dnb",
		name: "DNB",
		website: "dnb.no",
		locations: &["NO", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "ubs",
		name: "UBS",
		website: "ubs.com",
		locations: &["CH", "EU", "US", "SG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "credit-suisse",
		name: "Credit Suisse",
		website: "credit-suisse.com",
		locations: &["CH", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "postfinance",
		name: "PostFinance",
		website: "postfinance.ch",
		locations: &["CH", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "erste-group",
		name: "Erste Group",
		website: "erstegroup.com",
		locations: &["AT", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "raiffeisen-bank-international",
		name: "Raiffeisen Bank International",
		website: "rbinternational.com",
		locations: &["AT", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "pko-bank-polski",
		name: "PKO Bank Polski",
		website: "pkobp.pl",
		locations: &["PL", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "mbank",
		name: "mBank",
		website: "mbank.pl",
		locations: &["PL", "EU"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "kbc-bank",
		name: "KBC Bank",
		website: "kbc.com",
		locations: &["BE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "belfius",
		name: "Belfius",
		website: "belfius.be",
		locations: &["BE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "aib",
		name: "AIB",
		website: "aib.ie",
		locations: &["IE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "bank-of-ireland",
		name: "Bank of Ireland",
		website: "bankofireland.com",
		locations: &["IE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "permanent-tsb",
		name: "Permanent TSB",
		website: "permanenttsb.ie",
		locations: &["IE", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "millennium-bcp",
		name: "Millennium bcp",
		website: "millenniumbcp.pt",
		locations: &["PT", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "novo-banco",
		name: "Novo Banco",
		website: "novobanco.pt",
		locations: &["PT", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "standard-chartered",
		name: "Standard Chartered",
		website: "sc.com",
		locations: &["GB", "HK", "SG", "AE"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "dbs-bank",
		name: "DBS Bank",
		website: "dbs.com",
		locations: &["SG", "HK"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("SG", 1)],
	},
	SeedInstitution {
		slug: "ocbc-bank",
		name: "OCBC Bank",
		website: "ocbc.com",
		locations: &["SG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("SG", 2)],
	},
	SeedInstitution {
		slug: "uob",
		name: "UOB",
		website: "uob.com.sg",
		locations: &["SG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("SG", 3)],
	},
	SeedInstitution {
		slug: "hang-seng-bank",
		name: "Hang Seng Bank",
		website: "hangseng.com",
		locations: &["HK"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("HK", 1)],
	},
	SeedInstitution {
		slug: "bank-of-china-hong-kong",
		name: "Bank of China (Hong Kong)",
		website: "bochk.com",
		locations: &["HK"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("HK", 2)],
	},
	SeedInstitution {
		slug: "hsbc-hong-kong",
		name: "HSBC Hong Kong",
		website: "hsbc.com.hk",
		locations: &["HK"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("HK", 3)],
	},
	SeedInstitution {
		slug: "mizuho-bank",
		name: "Mizuho Bank",
		website: "mizuhogroup.com",
		locations: &["JP"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("JP", 1)],
	},
	SeedInstitution {
		slug: "mufg-bank",
		name: "MUFG Bank",
		website: "mufg.jp",
		locations: &["JP"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("JP", 2)],
	},
	SeedInstitution {
		slug: "smbc",
		name: "SMBC",
		website: "smbc.co.jp",
		locations: &["JP"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("JP", 3)],
	},
	SeedInstitution {
		slug: "resona-bank",
		name: "Resona Bank",
		website: "resonabank.co.jp",
		locations: &["JP"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "china-construction-bank",
		name: "China Construction Bank",
		website: "ccb.com",
		locations: &["CN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CN", 1)],
	},
	SeedInstitution {
		slug: "icbc",
		name: "Industrial and Commercial Bank of China",
		website: "icbc.com.cn",
		locations: &["CN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CN", 2)],
	},
	SeedInstitution {
		slug: "agricultural-bank-of-china",
		name: "Agricultural Bank of China",
		website: "abchina.com",
		locations: &["CN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CN", 3)],
	},
	SeedInstitution {
		slug: "bank-of-china",
		name: "Bank of China",
		website: "bankofchina.com",
		locations: &["CN", "HK"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CN", 4)],
	},
	SeedInstitution {
		slug: "china-merchants-bank",
		name: "China Merchants Bank",
		website: "cmbchina.com",
		locations: &["CN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CN", 5)],
	},
	SeedInstitution {
		slug: "postal-savings-bank-of-china",
		name: "Postal Savings Bank of China",
		website: "psbc.com",
		locations: &["CN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "hdfc-bank",
		name: "HDFC Bank",
		website: "hdfcbank.com",
		locations: &["IN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("IN", 1)],
	},
	SeedInstitution {
		slug: "icici-bank",
		name: "ICICI Bank",
		website: "icicibank.com",
		locations: &["IN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("IN", 2)],
	},
	SeedInstitution {
		slug: "state-bank-of-india",
		name: "State Bank of India",
		website: "sbi.co.in",
		locations: &["IN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("IN", 3)],
	},
	SeedInstitution {
		slug: "axis-bank",
		name: "Axis Bank",
		website: "axisbank.com",
		locations: &["IN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("IN", 4)],
	},
	SeedInstitution {
		slug: "kotak-mahindra-bank",
		name: "Kotak Mahindra Bank",
		website: "kotak.com",
		locations: &["IN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("IN", 5)],
	},
	SeedInstitution {
		slug: "yes-bank",
		name: "Yes Bank",
		website: "yesbank.in",
		locations: &["IN"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "banco-do-brasil",
		name: "Banco do Brasil",
		website: "bb.com.br",
		locations: &["BR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("BR", 1)],
	},
	SeedInstitution {
		slug: "itau-unibanco",
		name: "Itau Unibanco",
		website: "itau.com.br",
		locations: &["BR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("BR", 2)],
	},
	SeedInstitution {
		slug: "banco-bradesco",
		name: "Banco Bradesco",
		website: "bradesco.com.br",
		locations: &["BR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("BR", 3)],
	},
	SeedInstitution {
		slug: "caixa-economica-federal",
		name: "Caixa Economica Federal",
		website: "caixa.gov.br",
		locations: &["BR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("BR", 4)],
	},
	SeedInstitution {
		slug: "nubank",
		name: "Nubank",
		website: "nubank.com.br",
		locations: &["BR", "MX", "CO"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[("BR", 5)],
	},
	SeedInstitution {
		slug: "banco-inter",
		name: "Banco Inter",
		website: "bancointer.com.br",
		locations: &["BR"],
		is_digital_bank: true,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "banco-de-chile",
		name: "Banco de Chile",
		website: "bancochile.cl",
		locations: &["CL"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CL", 1)],
	},
	SeedInstitution {
		slug: "bancoestado",
		name: "BancoEstado",
		website: "bancoestado.cl",
		locations: &["CL"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("CL", 2)],
	},
	SeedInstitution {
		slug: "bbva-mexico",
		name: "BBVA Mexico",
		website: "bbva.mx",
		locations: &["MX"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("MX", 1)],
	},
	SeedInstitution {
		slug: "banorte",
		name: "Banorte",
		website: "banorte.com",
		locations: &["MX"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("MX", 2)],
	},
	SeedInstitution {
		slug: "santander-mexico",
		name: "Santander Mexico",
		website: "santander.com.mx",
		locations: &["MX"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("MX", 3)],
	},
	SeedInstitution {
		slug: "commonwealth-bank",
		name: "Commonwealth Bank",
		website: "commbank.com.au",
		locations: &["AU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("AU", 1)],
	},
	SeedInstitution {
		slug: "westpac",
		name: "Westpac",
		website: "westpac.com.au",
		locations: &["AU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("AU", 2)],
	},
	SeedInstitution {
		slug: "anz",
		name: "ANZ",
		website: "anz.com.au",
		locations: &["AU", "NZ"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("AU", 3), ("NZ", 1)],
	},
	SeedInstitution {
		slug: "nab",
		name: "NAB",
		website: "nab.com.au",
		locations: &["AU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("AU", 4)],
	},
	SeedInstitution {
		slug: "macquarie",
		name: "Macquarie",
		website: "macquarie.com",
		locations: &["AU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("AU", 5)],
	},
	SeedInstitution {
		slug: "first-national-bank-sa",
		name: "First National Bank (South Africa)",
		website: "fnb.co.za",
		locations: &["ZA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("ZA", 1)],
	},
	SeedInstitution {
		slug: "standard-bank",
		name: "Standard Bank",
		website: "standardbank.co.za",
		locations: &["ZA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("ZA", 2)],
	},
	SeedInstitution {
		slug: "absa",
		name: "Absa",
		website: "absa.co.za",
		locations: &["ZA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("ZA", 3)],
	},
	SeedInstitution {
		slug: "nedbank",
		name: "Nedbank",
		website: "nedbank.co.za",
		locations: &["ZA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "firstbank-nigeria",
		name: "FirstBank Nigeria",
		website: "firstbanknigeria.com",
		locations: &["NG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("NG", 1)],
	},
	SeedInstitution {
		slug: "gtbank",
		name: "Guaranty Trust Bank",
		website: "gtbank.com",
		locations: &["NG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("NG", 2)],
	},
	SeedInstitution {
		slug: "access-bank",
		name: "Access Bank",
		website: "accessbankplc.com",
		locations: &["NG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("NG", 3)],
	},
	SeedInstitution {
		slug: "equity-bank",
		name: "Equity Bank",
		website: "equitygroupholdings.com",
		locations: &["KE"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("KE", 1)],
	},
	SeedInstitution {
		slug: "kcb-bank",
		name: "KCB Bank",
		website: "kcbgroup.com",
		locations: &["KE"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("KE", 2)],
	},
	SeedInstitution {
		slug: "emirates-nbd",
		name: "Emirates NBD",
		website: "emiratesnbd.com",
		locations: &["AE"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("AE", 1)],
	},
	SeedInstitution {
		slug: "first-abu-dhabi-bank",
		name: "First Abu Dhabi Bank",
		website: "bankfab.com",
		locations: &["AE"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("AE", 2)],
	},
	SeedInstitution {
		slug: "riyad-bank",
		name: "Riyad Bank",
		website: "riyadbank.com",
		locations: &["SA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("SA", 1)],
	},
	SeedInstitution {
		slug: "al-rajhi-bank",
		name: "Al Rajhi Bank",
		website: "alrajhibank.com.sa",
		locations: &["SA"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("SA", 2)],
	},
	SeedInstitution {
		slug: "bank-leumi",
		name: "Bank Leumi",
		website: "leumi.co.il",
		locations: &["IL"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "hapoalim",
		name: "Bank Hapoalim",
		website: "bankhapoalim.co.il",
		locations: &["IL"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "garanti-bbva",
		name: "Garanti BBVA",
		website: "garantibbva.com.tr",
		locations: &["TR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "isbank",
		name: "Isbank",
		website: "isbank.com.tr",
		locations: &["TR"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "alpha-bank",
		name: "Alpha Bank",
		website: "alphabank.gr",
		locations: &["GR", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "eurobank",
		name: "Eurobank",
		website: "eurobank.gr",
		locations: &["GR", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "bank-pekao",
		name: "Bank Pekao",
		website: "pekao.com.pl",
		locations: &["PL", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "otp-bank",
		name: "OTP Bank",
		website: "otpbank.hu",
		locations: &["HU", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "bankia",
		name: "Bankia",
		website: "bankia.es",
		locations: &["ES", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "sabadell",
		name: "Banco Sabadell",
		website: "bancsabadell.com",
		locations: &["ES", "EU"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[],
	},
	SeedInstitution {
		slug: "new-zealand-anz",
		name: "ANZ New Zealand",
		website: "anz.co.nz",
		locations: &["NZ"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("NZ", 2)],
	},
	SeedInstitution {
		slug: "asb-bank",
		name: "ASB Bank",
		website: "asb.co.nz",
		locations: &["NZ"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("NZ", 3)],
	},
	SeedInstitution {
		slug: "kiwibank",
		name: "Kiwibank",
		website: "kiwibank.co.nz",
		locations: &["NZ"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("NZ", 4)],
	},
	SeedInstitution {
		slug: "rabobank-new-zealand",
		name: "Rabobank New Zealand",
		website: "rabobank.co.nz",
		locations: &["NZ"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("NZ", 5)],
	},
	SeedInstitution {
		slug: "bank-mandiri",
		name: "Bank Mandiri",
		website: "bankmandiri.co.id",
		locations: &["ID"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("ID", 1)],
	},
	SeedInstitution {
		slug: "bca",
		name: "Bank Central Asia (BCA)",
		website: "bca.co.id",
		locations: &["ID"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("ID", 2)],
	},
	SeedInstitution {
		slug: "maybank",
		name: "Maybank",
		website: "maybank.com",
		locations: &["MY", "SG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("MY", 1)],
	},
	SeedInstitution {
		slug: "cimb-bank",
		name: "CIMB Bank",
		website: "cimb.com",
		locations: &["MY", "SG"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("MY", 2)],
	},
	SeedInstitution {
		slug: "bangkok-bank",
		name: "Bangkok Bank",
		website: "bangkokbank.com",
		locations: &["TH"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("TH", 1)],
	},
	SeedInstitution {
		slug: "kasikornbank",
		name: "Kasikornbank",
		website: "kasikornbank.com",
		locations: &["TH"],
		is_digital_bank: false,
		plaid_institution_id: None,
		popular_ranks: &[("TH", 2)],
	},
];
/// The catalogue entries actually seeded, matching Dart's `.take(100)`.
pub fn seed_institutions() -> &'static [SeedInstitution] {
	&INSTITUTION_CATALOG[..INSTITUTION_CATALOG.len().min(SEED_LIMIT)]
}

/// Seeds or updates the institution catalogue and its location metadata.
///
/// Safe to call repeatedly: existing rows are updated in place, missing rows
/// are inserted, and locations no longer present in the seed are removed. Safe
/// to call at once too: a row another call added meanwhile is taken as it is.
pub async fn ensure_catalog_seeded(db: &Db) -> Result<(), ApiError> {
	let seeds = seed_institutions();
	let seed_slugs: HashSet<&str> = seeds.iter().map(|seed| seed.slug).collect();
	let existing_institutions = Institution::query().all(db).await?;
	let mut institution_by_slug: HashMap<String, Institution> = existing_institutions
		.into_iter()
		.filter(|institution| seed_slugs.contains(institution.slug.as_str()))
		.map(|institution| (institution.slug.clone(), institution))
		.collect();

	let mut institution_ids_by_slug: HashMap<&str, Id<Institution>> = HashMap::new();

	for seed in seeds {
		let existing = institution_by_slug.remove(seed.slug);
		let persisted = match existing {
			None => {
				NewInstitution {
					slug: seed.slug.to_owned(),
					name: seed.name.to_owned(),
					website: Some(seed.website.to_owned()),
					plaid_institution_id: seed.plaid_institution_id.map(str::to_owned),
					is_digital_bank: seed.is_digital_bank,
				}
				.upsert(db, |institution| institution.slug)
				.await?
			}
			Some(mut existing) => {
				if existing.name != seed.name
					|| existing.website.as_deref() != Some(seed.website)
					|| existing.plaid_institution_id.as_deref() != seed.plaid_institution_id
					|| existing.is_digital_bank != seed.is_digital_bank
				{
					existing.name = seed.name.to_owned();
					existing.website = Some(seed.website.to_owned());
					existing.plaid_institution_id = seed.plaid_institution_id.map(str::to_owned);
					existing.is_digital_bank = seed.is_digital_bank;
					existing.save(db).await?;
				}
				existing
			}
		};
		institution_ids_by_slug.insert(seed.slug, persisted.id);
	}

	let institution_ids: HashSet<Id<Institution>> =
		institution_ids_by_slug.values().copied().collect();
	let existing_locations: Vec<InstitutionLocation> = InstitutionLocation::query()
		.all(db)
		.await?
		.into_iter()
		.filter(|location| institution_ids.contains(&location.institution_id))
		.collect();
	let mut location_by_key: HashMap<(Id<Institution>, String), InstitutionLocation> =
		existing_locations
			.iter()
			.cloned()
			.map(|location| {
				(
					(location.institution_id, location.location_code.clone()),
					location,
				)
			})
			.collect();
	let mut expected_codes_by_institution_id: HashMap<Id<Institution>, HashSet<String>> =
		HashMap::new();

	for seed in seeds {
		let Some(&institution_id) = institution_ids_by_slug.get(seed.slug) else {
			continue;
		};
		let mut location_codes: HashSet<&str> = seed.locations.iter().copied().collect();
		location_codes.extend(seed.popular_ranks.iter().map(|(code, _)| *code));
		let mut normalized_codes = HashSet::new();

		for raw_code in location_codes {
			let Some(code) = normalize_location_code(Some(raw_code)) else {
				continue;
			};
			normalized_codes.insert(code.clone());
			let key = (institution_id, code.clone());
			let rank = seed
				.popular_ranks
				.iter()
				.find(|(popular_code, _)| *popular_code == code)
				.map(|(_, rank)| *rank);
			let is_popular = rank.is_some();

			match location_by_key.get(&key).cloned() {
				None => {
					let created = NewInstitutionLocation {
						institution_id,
						location_code: code,
						is_popular,
						popularity_rank: rank,
					}
					.upsert(db, |location| {
						(location.institution_id, location.location_code)
					})
					.await?;
					location_by_key.insert(key, created);
				}
				Some(mut existing) => {
					if existing.is_popular != is_popular || existing.popularity_rank != rank {
						existing.is_popular = is_popular;
						existing.popularity_rank = rank;
						existing.save(db).await?;
						location_by_key.insert(key, existing);
					}
				}
			}
		}

		expected_codes_by_institution_id.insert(institution_id, normalized_codes);
	}

	let stale_ids: Vec<Id<InstitutionLocation>> = existing_locations
		.iter()
		.filter(|location| {
			expected_codes_by_institution_id
				.get(&location.institution_id)
				.is_some_and(|expected| !expected.contains(&location.location_code))
		})
		.map(|location| location.id)
		.collect();
	for id in stale_ids {
		InstitutionLocation::query()
			.filter(|location| location.id.eq(id))
			.delete(db)
			.await?;
	}

	Ok(())
}

/// Lists the seeded catalogue sorted for a location's popular options.
pub async fn list_catalog(
	db: &Db,
	location_code: Option<&str>,
) -> Result<Vec<Institution>, ApiError> {
	let ranked = catalog_for(db, location_code).await?;
	Ok(ranked
		.into_iter()
		.map(|(institution, _)| institution)
		.collect())
}

/// How near a location an institution is known to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Serves {
	/// It is listed for the location itself.
	Here,
	/// It is listed for the region around it.
	Nearby,
	/// It is listed for neither. Being popular everywhere only ranks one.
	Elsewhere,
}

/// [`list_catalog`], with how near that location each institution is.
pub(crate) async fn catalog_for(
	db: &Db,
	location_code: Option<&str>,
) -> Result<Vec<(Institution, Serves)>, ApiError> {
	ensure_catalog_seeded(db).await?;

	let normalized_location =
		normalize_location_code(location_code).unwrap_or_else(|| "US".to_owned());
	let mut institutions = Institution::query()
		.order_by(|institution| institution.name.asc())
		.all(db)
		.await?;
	if institutions.is_empty() {
		return Ok(Vec::new());
	}

	let markers = location_markers(&normalized_location);
	let mut meta_by_institution_id: HashMap<Id<Institution>, (bool, i32)> = HashMap::new();
	let mut serving: HashMap<Id<Institution>, Serves> = HashMap::new();
	for location in InstitutionLocation::query().all(db).await? {
		if !markers.contains(&location.location_code) {
			continue;
		}
		if location.location_code != "GLOBAL" {
			let near = if location.location_code == normalized_location {
				Serves::Here
			} else {
				Serves::Nearby
			};
			let nearest = serving.entry(location.institution_id).or_insert(near);
			*nearest = near.min(*nearest);
		}
		let rank = location.popularity_rank.unwrap_or(9999);
		match meta_by_institution_id.entry(location.institution_id) {
			Entry::Vacant(slot) => {
				slot.insert((location.is_popular, rank));
			}
			Entry::Occupied(mut slot) => {
				let (current_popular, current_rank) = *slot.get();
				slot.insert((
					current_popular || location.is_popular,
					current_rank.min(rank),
				));
			}
		}
	}

	institutions.sort_by(|a, b| {
		let a_meta = meta_by_institution_id.get(&a.id).copied();
		let b_meta = meta_by_institution_id.get(&b.id).copied();

		let a_popular = a_meta.is_some_and(|meta| meta.0);
		let b_popular = b_meta.is_some_and(|meta| meta.0);
		if a_popular != b_popular {
			return if a_popular {
				Ordering::Less
			} else {
				Ordering::Greater
			};
		}

		if a_popular && b_popular {
			let by_rank = a_meta
				.map_or(9999, |meta| meta.1)
				.cmp(&b_meta.map_or(9999, |meta| meta.1));
			if by_rank != Ordering::Equal {
				return by_rank;
			}
		}

		if a.is_digital_bank != b.is_digital_bank {
			return if a.is_digital_bank {
				Ordering::Less
			} else {
				Ordering::Greater
			};
		}

		a.name.to_lowercase().cmp(&b.name.to_lowercase())
	});

	Ok(institutions
		.into_iter()
		.map(|institution| {
			let near = serving
				.get(&institution.id)
				.copied()
				.unwrap_or(Serves::Elsewhere);
			(institution, near)
		})
		.collect())
}

/// Resolves a Plaid institution ID or display name to a seeded institution id.
pub async fn resolve_institution_id(
	db: &Db,
	plaid_institution_id: Option<&str>,
	institution_name: Option<&str>,
) -> Result<Option<Id<Institution>>, ApiError> {
	ensure_catalog_seeded(db).await?;

	if let Some(plaid_institution_id) = plaid_institution_id
		.map(str::trim)
		.filter(|value| !value.is_empty())
	{
		let by_plaid_id = Institution::query()
			.filter(|institution| {
				institution
					.plaid_institution_id
					.eq(Some(plaid_institution_id.to_owned()))
			})
			.first(db)
			.await?;
		if let Some(institution) = by_plaid_id {
			return Ok(Some(institution.id));
		}
	}

	let Some(institution_name) = institution_name
		.map(str::trim)
		.filter(|value| !value.is_empty())
	else {
		return Ok(None);
	};

	let exact = Institution::query()
		.filter(|institution| institution.name.eq(institution_name.to_owned()))
		.first(db)
		.await?;
	if let Some(institution) = exact {
		return Ok(Some(institution.id));
	}

	let slug = slugify(institution_name);
	let by_slug = Institution::query()
		.filter(|institution| institution.slug.eq(slug))
		.first(db)
		.await?;
	Ok(by_slug.map(|institution| institution.id))
}

/// Trims and uppercases a location code, treating blank values as absent.
pub fn normalize_location_code(location_code: Option<&str>) -> Option<String> {
	let normalized = location_code?.trim().to_uppercase();
	if normalized.is_empty() {
		None
	} else {
		Some(normalized)
	}
}

fn location_markers(normalized_location: &str) -> HashSet<String> {
	let mut markers = HashSet::from([normalized_location.to_owned(), "GLOBAL".to_owned()]);
	if EUROPE_LOCATION_CODES.contains(&normalized_location) {
		markers.insert("EU".to_owned());
	}
	markers
}

fn slugify(raw: &str) -> String {
	let lower = raw.to_lowercase();
	let mut compact = String::new();
	let mut previous_dash = false;
	for ch in lower.chars() {
		if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
			compact.push(ch);
			previous_dash = false;
		} else if !previous_dash {
			compact.push('-');
			previous_dash = true;
		}
	}
	compact.trim_matches('-').to_owned()
}

/// Handles `/institution/list` and `/institution/search`.
pub async fn handle(
	state: &BackendState,
	fmt: WireFormat,
	body: &Value,
) -> Result<Response, ApiError> {
	let location_code = body.get("locationCode").and_then(Value::as_str);
	let mut institutions = list_catalog(&state.db, location_code).await?;
	if let Some(query) = body
		.get("query")
		.and_then(Value::as_str)
		.map(str::trim)
		.map(str::to_lowercase)
		.filter(|query| !query.is_empty())
	{
		institutions.retain(|institution| {
			institution.name.to_lowercase().contains(&query)
				|| institution
					.website
					.as_deref()
					.is_some_and(|website| website.to_lowercase().contains(&query))
		});
	}
	let out: Vec<Value> = institutions
		.into_iter()
		.map(|institution| {
			json!({
				"id": institution.id.to_string(),
				"slug": institution.slug,
				"name": institution.name,
				"website": institution.website,
				"plaidInstitutionId": institution.plaid_institution_id,
				"isDigitalBank": institution.is_digital_bank,
				"createdAt": institution.created_at.to_rfc3339(),
			})
		})
		.collect();
	Ok(encode_response(fmt, &out))
}

#[cfg(test)]
mod tests {
	use axum::Router;
	use axum::body::Body;
	use axum::body::to_bytes;
	use axum::http::Request;
	use axum::http::StatusCode;
	use axum::http::header;
	use serde_json::Value;
	use serde_json::json;
	use tower::ServiceExt;

	use super::*;
	use crate::api::state::BackendState;

	async fn test_state() -> BackendState {
		let db = openbudget_db::open_in_memory().await.unwrap();
		BackendState::new(
			db,
			"https://app.openbudget.test",
			b"synthetic-signing-key-for-institution-test",
			None,
		)
		.unwrap()
	}

	async fn authed_app(state: &BackendState) -> (Router, String) {
		let auth = crate::api::auth::register_email_password(
			state,
			"institutions@openbudget.test",
			"SyntheticPassphrase1!",
			&leptoskit_auth::RequestInfo::default(),
		)
		.await
		.unwrap();
		(crate::api::router::<()>(state.clone()), auth.token)
	}

	async fn call_institution(
		app: &Router,
		token: &str,
		method: &str,
		payload: Value,
	) -> Vec<Value> {
		let response = app
			.clone()
			.oneshot(
				Request::post(format!("/institution/{method}"))
					.header(header::AUTHORIZATION, format!("Bearer {token}"))
					.header(header::CONTENT_TYPE, "application/json")
					.header(header::ACCEPT, "application/json")
					.body(Body::from(payload.to_string()))
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::OK);
		let bytes = to_bytes(response.into_body(), 1_000_000).await.unwrap();
		let value: Value = serde_json::from_slice(&bytes).unwrap();
		value.as_array().unwrap().clone()
	}

	fn expected_location_count(seeds: &[SeedInstitution]) -> usize {
		seeds
			.iter()
			.map(|seed| {
				let mut codes = HashSet::new();
				for raw in seed.locations {
					if let Some(code) = normalize_location_code(Some(raw)) {
						codes.insert(code);
					}
				}
				for (raw, _) in seed.popular_ranks {
					if let Some(code) = normalize_location_code(Some(raw)) {
						codes.insert(code);
					}
				}
				codes.len()
			})
			.sum()
	}

	#[tokio::test]
	async fn when_listing_catalog_then_seeded_institutions_are_returned() {
		let state = test_state().await;
		let (app, token) = authed_app(&state).await;

		let institutions = call_institution(&app, &token, "list", json!({})).await;

		assert!(institutions.len() >= 100);
		assert!(institutions.iter().any(|institution| {
			institution["name"]
				.as_str()
				.unwrap_or_default()
				.to_lowercase()
				== "jpmorgan chase"
		}));
		assert!(
			institutions
				.iter()
				.any(|institution| institution["isDigitalBank"].as_bool() == Some(true))
		);
	}

	#[tokio::test]
	async fn when_listing_with_gb_location_then_popular_gb_institutions_are_prioritized() {
		let state = test_state().await;
		let (app, token) = authed_app(&state).await;

		let gb_institutions =
			call_institution(&app, &token, "list", json!({ "locationCode": "GB" })).await;
		let us_institutions =
			call_institution(&app, &token, "list", json!({ "locationCode": "US" })).await;

		let gb_top_ten: Vec<&Value> = gb_institutions.iter().take(10).collect();
		let gb_top_ten_ids: Vec<&str> = gb_top_ten
			.iter()
			.map(|institution| institution["id"].as_str().unwrap_or_default())
			.collect();
		let us_top_ten_ids: Vec<&str> = us_institutions
			.iter()
			.take(10)
			.map(|institution| institution["id"].as_str().unwrap_or_default())
			.collect();

		assert!(!gb_top_ten.is_empty());
		assert!(
			gb_top_ten
				.iter()
				.any(|institution| institution["isDigitalBank"].as_bool() == Some(true))
		);
		assert_ne!(gb_top_ten_ids, us_top_ten_ids);
	}

	#[tokio::test]
	async fn when_catalog_is_seeded_then_institutions_can_belong_to_multiple_regions() {
		let state = test_state().await;
		ensure_catalog_seeded(&state.db).await.unwrap();

		let wise = Institution::query()
			.filter(|institution| institution.slug.eq("wise".to_owned()))
			.first(&state.db)
			.await
			.unwrap()
			.expect("expected seeded institution \"wise\" with a persistent id");
		let locations = InstitutionLocation::query()
			.filter(|location| location.institution_id.eq(wise.id))
			.all(&state.db)
			.await
			.unwrap();
		let regions: HashSet<String> = locations
			.into_iter()
			.map(|location| location.location_code)
			.collect();

		assert!(regions.len() >= 2);
		for region in ["GB", "EU", "US"] {
			assert!(regions.contains(region));
		}
	}

	#[tokio::test]
	async fn when_catalog_is_seeded_then_count_matches_catalogue_and_reseeding_changes_nothing() {
		let state = test_state().await;
		let seeds = seed_institutions();

		// The Dart file defines 132 catalogue entries; the server seeds the first 100.
		assert_eq!(INSTITUTION_CATALOG.len(), 132);
		assert_eq!(seeds.len(), 100);

		ensure_catalog_seeded(&state.db).await.unwrap();
		let first_institutions = Institution::query()
			.order_by(|institution| institution.slug.asc())
			.all(&state.db)
			.await
			.unwrap();
		let first_locations = InstitutionLocation::query()
			.order_by(|location| location.id.asc())
			.all(&state.db)
			.await
			.unwrap();

		assert_eq!(first_institutions.len(), seeds.len());
		assert_eq!(first_locations.len(), expected_location_count(seeds));
		let first_institution_ids: HashSet<Id<Institution>> = first_institutions
			.iter()
			.map(|institution| institution.id)
			.collect();
		let first_location_ids: HashSet<Id<InstitutionLocation>> =
			first_locations.iter().map(|location| location.id).collect();
		let first_location_keys: HashSet<(Id<Institution>, String)> = first_locations
			.iter()
			.map(|location| (location.institution_id, location.location_code.clone()))
			.collect();

		ensure_catalog_seeded(&state.db).await.unwrap();
		let second_institutions = Institution::query()
			.order_by(|institution| institution.slug.asc())
			.all(&state.db)
			.await
			.unwrap();
		let second_locations = InstitutionLocation::query()
			.order_by(|location| location.id.asc())
			.all(&state.db)
			.await
			.unwrap();

		assert_eq!(second_institutions.len(), first_institutions.len());
		assert_eq!(second_locations.len(), first_locations.len());
		assert_eq!(
			second_institutions
				.iter()
				.map(|institution| institution.id)
				.collect::<HashSet<_>>(),
			first_institution_ids
		);
		assert_eq!(
			second_locations
				.iter()
				.map(|location| location.id)
				.collect::<HashSet<_>>(),
			first_location_ids
		);
		assert_eq!(
			second_locations
				.iter()
				.map(|location| (location.institution_id, location.location_code.clone()))
				.collect::<HashSet<_>>(),
			first_location_keys
		);
		assert_eq!(
			second_institutions
				.iter()
				.map(|institution| (
					institution.slug.clone(),
					institution.name.clone(),
					institution.website.clone(),
					institution.plaid_institution_id.clone(),
					institution.is_digital_bank,
				))
				.collect::<Vec<_>>(),
			first_institutions
				.iter()
				.map(|institution| (
					institution.slug.clone(),
					institution.name.clone(),
					institution.website.clone(),
					institution.plaid_institution_id.clone(),
					institution.is_digital_bank,
				))
				.collect::<Vec<_>>()
		);
		assert_eq!(
			second_locations
				.iter()
				.map(|location| (
					location.institution_id,
					location.location_code.clone(),
					location.is_popular,
					location.popularity_rank,
				))
				.collect::<Vec<_>>(),
			first_locations
				.iter()
				.map(|location| (
					location.institution_id,
					location.location_code.clone(),
					location.is_popular,
					location.popularity_rank,
				))
				.collect::<Vec<_>>()
		);
	}

	#[tokio::test]
	async fn search_alias_and_query_match_name_or_website() {
		let state = test_state().await;
		let (app, token) = authed_app(&state).await;

		let by_name =
			call_institution(&app, &token, "search", json!({ "query": "jpmorgan" })).await;
		assert_eq!(by_name.len(), 1);
		assert_eq!(by_name[0]["slug"], "jpmorgan-chase");

		let by_website =
			call_institution(&app, &token, "list", json!({ "query": "wise.com" })).await;
		assert!(
			by_website
				.iter()
				.any(|institution| institution["slug"] == "wise")
		);
	}
}
