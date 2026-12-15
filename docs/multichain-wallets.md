# Multi-chain wallets

November 2026 design proposal. See [native history](native-history.md) for the current limitations on provider access.
See also [data model](data-model.md), [tax jurisdictions](tax-jurisdictions.md) and [Money guide](money-guide.md).

The proposal covers read-only wallet support across networks, address validation, pricing, account sync and the user interface.

Viewing is read-only. OpenBudget never holds a private key, never asks for one, and never signs anything.

Contents:

1. [Decisions at a glance](#1-decisions-at-a-glance)
2. [Chains](#3-chains)
3. [Data sources](#4-data-sources)
4. [Address input and validation](#5-address-input-and-validation)
5. [Prices, spam and staleness](#6-prices-spam-and-staleness)
6. [Schema](#7-schema)
7. [Sync](#8-sync)
8. [App](#9-app)
9. [Owner decisions](#11-owner-decisions)
10. [Risks](#12-risks)
11. [Sources](#13-sources)

## 1. Decisions at a glance

1. **Read-only, from the server, never keys.** The server reads public chain data for an address. The shared address parser refuses private keys, recovery phrases and extended private keys on the device, before anything is sent ([section 5.3](#53-inputs-we-refuse)).
2. **Launch set:** Solana (as today), Bitcoin (addresses and `xpub`, `ypub` and `zpub` keys), seven EVM chains from one address (Ethereum, Base, Arbitrum One, OP Mainnet, Polygon PoS, BNB Smart Chain and Avalanche C-Chain), Tron and the XRP Ledger. **Later set**, in order: Hyperliquid, Dogecoin and Litecoin, Cardano, TON, Sui and Aptos.
3. **One wallet is one address, or one HD key, in one chain family, and it values one crypto account.** An EVM wallet reads several networks. Every holding records its network, so holdings group by chain.
4. **Data sources:** Alchemy for the EVM chains. Free per-chain infrastructure everywhere else: Esplora (mempool.space, with Blockstream as fallback) for Bitcoin, TronGrid for Tron and the public XRP Ledger servers. Helius stays for Solana. Every source sits behind the existing `WalletProvider` seam.
5. **Prices:** CoinGecko on a paid plan (Basic, $35 a month, which carries the commercial licence) prices every chain except Solana. DefiLlama is the keyless fallback. Solana keeps Helius, Jupiter and Magic Eden. Price services receive asset ids, never wallet addresses.
6. **A holding counts toward net worth only when it is priced and not suspected spam.** The classifier runs on every chain, including Solana. The user can hide or allow any holding, and that choice survives syncs.
7. **A cached price counts for 7 days.** After that, the holding is unpriced until a source quotes it again. The app shows how old each network's amounts are, from its last successful read, and marks old prices.
8. **Storage.** The native schema lives in `crates/openbudget-db/src/billing_wallets.rs`.
9. **Reads and revaluations are separate.** A chain read (quantities) happens on connect, on pull-to-refresh, and on a plan cadence: every 24 hours on the free plan and every 6 hours on Plus. A revaluation (prices only, no chain calls) runs for every wallet every hour.
10. **New chains launch holdings-only.** Transaction history follows chain by chain (EVM, Bitcoin, Tron, then the XRP Ledger), feeding the tax lot engine in [`tax-jurisdictions.md`](tax-jurisdictions.md#48-digital-assets-and-capital-gains) (tasks C7 and C9). Solana keeps its history.
11. **Names such as ENS and SNS are out at launch.** ENS comes first if users ask.
12. **The app has one paste field that detects the chain.** Each chain is a perforated stamp in a Riso spot ink. Holdings group by chain, and net worth breaks down by chain and by asset.

## 3. Chains

### 3.1 Launch set

Market ranks are from CoinGecko-based rankings on 1 and 13 November 2026 ([section 13](#13-sources)). Together, the launch set holds every asset ranked 1 to 8: BTC, ETH, USDT, BNB, XRP, USDC, SOL and TRX.

| Chain                                                                                         | Why it is in                                                                                                                                                                                                                        | How practical the reads are                                                                                |
| --------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| **Solana**                                                                                    | Built already.                                                                                                                                                                                                                      | Unchanged (Helius).                                                                                        |
| **Bitcoin**                                                                                   | The largest asset, and the one most often held in self-custody, usually in an HD wallet that shows the user an `xpub` or `zpub` rather than one address.                                                                            | Free Esplora APIs. HD keys need our own derivation and gap scan ([section 5.4](#54-extended-public-keys)). |
| **Ethereum, Base, Arbitrum One, OP Mainnet, Polygon PoS, BNB Smart Chain, Avalanche C-Chain** | Ethereum is the second-largest asset and the home of most tokens and stablecoins. BNB is ranked 4. The others are where most EVM users and activity sit. One address is valid on all seven, so one integration covers seven chains. | No RPC lists a wallet's tokens, so this needs an indexer. One Alchemy request reads up to five networks.   |
| **Tron**                                                                                      | TRX is ranked 8. Tron and Ethereum carry the two largest USDT supplies, and Tron USDT is an everyday dollar rail in Nigeria and other emerging markets. Nigeria is one of OpenBudget's launch tax countries.                        | One TronGrid call returns TRX, frozen TRX, TRC-10 and TRC-20 balances. A free key is needed.               |
| **XRP Ledger**                                                                                | XRP is ranked 5 or 6, with many self-custody holders.                                                                                                                                                                               | Public servers, no key. Two calls (`account_info`, `account_lines`). The cheapest chain to add.            |

### 3.2 Later set, in build order

1. **Hyperliquid** (HYPE ranked 9). It uses the same `0x` address as the EVM chains, and its public info API returns spot balances and staked HYPE with no key. It joins the EVM chain picker as one more network.
2. **Dogecoin and Litecoin** (DOGE about 9 to 12, LTC about 25). These are UTXO chains that reuse the Bitcoin code with different address versions. One provider decision is still open.
3. **Cardano** (ADA about 15 to 18). A Cardano wallet is a stake key with many addresses. Blockfrost reads it by stake address, with a free tier of 50,000 requests a day.
4. **TON.** Outside the top 30 by market cap, but it has a large user base through Telegram's built-in wallet. Toncenter's free key allows 10 requests a second.
5. **Sui** (about 30). Its JSON-RPC was switched off in October 2026, so the provider uses the GraphQL API.
6. **Aptos.** A small holder base. The Aptos Labs indexer needs a free Geomi key for usable limits.

### 3.3 Not planned now

- **Zcash and Monero** (ranked about 10 and 13). Shielded balances can only be read with a viewing key and a scan of the whole chain. A viewing key reveals every transaction, so OpenBudget would be holding a secret. Transparent Zcash addresses could reuse the UTXO path later if people ask.
- **More EVM chains** (Linea, Scroll, zkSync, Mantle, Unichain, Sonic, HyperEVM and others). Alchemy covers most of them, so each one is an enum value, a catalogue row and a test. Add them when users ask.
- **Bitcoin Cash, Stellar, Hedera, Cosmos chains, Polkadot and NEAR.** Each is its own integration for a small share of likely users. Alchemy's UTXO API covers Bitcoin Cash if it is ever wanted.
- **Bitcoin Ordinals, Runes and BRC-20, and Lightning.** The first three need specialised indexers. Lightning balances have no on-chain address to read.

### 3.4 What "holdings" means per chain

"v1" means the chain's first task delivers it. "Later" means a named follow-up. "Out" means not planned.

| Chain              | Native coin                                                             | Fungible tokens                                   | NFTs                                              | Staked                                                                           | DeFi positions                                                 |
| ------------------ | ----------------------------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------- | -------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| Solana             | v1 (today)                                                              | v1 (today)                                        | v1, valued by Magic Eden (today)                  | Later: stake accounts                                                            | Later                                                          |
| EVM seven          | v1: ETH on Ethereum, Base, Arbitrum and OP; POL; BNB; AVAX              | v1: ERC-20                                        | Later, with Alchemy's spam flags. Values optional | Liquid staking tokens (stETH, rETH) are ERC-20s, so v1. Validator staking is out | Later. LP and receipt tokens appear as tokens, mostly unpriced |
| Bitcoin            | v1, summed over every derived address                                   | Out (Runes, BRC-20)                               | Out (Ordinals)                                    | n/a                                                                              | n/a                                                            |
| Tron               | v1                                                                      | v1: TRC-20 and TRC-10                             | Out                                               | v1: frozen TRX (Stake 2.0) as `staked`                                           | Later                                                          |
| XRP Ledger         | v1, including the account reserve (owned but locked; noted in metadata) | v1: trust-line tokens. Multi-purpose tokens later | Later                                             | n/a                                                                              | Later: AMM LP tokens                                           |
| Hyperliquid        | v1 (HYPE spot)                                                          | v1: spot tokens                                   | n/a                                               | v1: staked HYPE                                                                  | Later: perp account value                                      |
| Dogecoin, Litecoin | v1                                                                      | n/a                                               | n/a                                               | n/a                                                                              | n/a                                                            |
| Cardano            | v1, across every address of the stake key                               | v1: native assets                                 | Later                                             | Delegated ADA stays spendable. Withdrawable rewards are v1 `unclaimedRewards`    | Later                                                          |
| TON                | v1                                                                      | v1: jettons                                       | Later                                             | Later. Liquid staking jettons are v1 as jettons                                  | Later                                                          |
| Sui                | v1                                                                      | v1: coins                                         | Later                                             | v1: staked SUI                                                                   | Later                                                          |
| Aptos              | v1                                                                      | v1: fungible assets and legacy coins              | Later                                             | Later: delegation pools                                                          | Later                                                          |

DeFi positions (lending, LP shares, perps) need protocol-by-protocol decoding. Zerion's API does that across EVM chains and Solana in one call. It is the natural choice if users ask for it ([section 4.1](#41-indexer-or-per-chain-infrastructure)).

## 4. Data sources

### 4.1 Indexer or per-chain infrastructure

A multichain indexer answers "what does this address hold?" across many chains in a few calls, with token metadata and often prices. Per-chain public infrastructure is free and swappable, but each chain is its own client. Figures were checked on 13 November 2026 and should be re-checked at sign-up.

| Option                              | Coverage                                                                                                                                                                | Free tier                             | Paid                                                  | Notes                                                                                                                                                                                                                                  |
| ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- | ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Alchemy** Portfolio API           | Ethereum, Solana and 30+ EVM chains. Also Bitcoin, Tron, Sui and Aptos RPC, and a paid UTXO add-on (Bitcoin, Bitcoin Cash, Litecoin, Dogecoin) that can track an `xpub` | 30 million compute units (CU) a month | Pay as you go, about $0.525 per million CU            | "Tokens by wallet" costs 360 CU a request for up to 2 addresses × 5 networks. It returns native and ERC-20 balances, metadata and prices. A failed network comes back as a partial error, not a failed request. No fungible spam flag. |
| **Zerion** API                      | 50+ EVM chains and Solana in one request per wallet. DeFi positions, interpreted history, a spam filter                                                                 | 2,000 requests a day, 3 a second      | $149 a month for 250,000 requests; $499 for 1 million | The best fit for DeFi later. Position, chart and P&L endpoints are capped at 25% of the quota. Proprietary shapes, so lock-in is high.                                                                                                 |
| **Moralis**                         | EVM chains and Solana. Balances with prices, spam flags, decoded history                                                                                                | None (trial on request)               | From $149 a month for 2 million CU                    | Starter and Pro plans require attribution.                                                                                                                                                                                             |
| **Dune Sim**                        | EVM balances and activity                                                                                                                                               | n/a                                   | n/a                                                   | Being wound down in 2026. Ruled out.                                                                                                                                                                                                   |
| **Per-chain public infrastructure** | Esplora (mempool.space, Blockstream), TronGrid, XRP Ledger servers, Toncenter, Blockfrost, Sui GraphQL, Aptos Labs                                                      | Free or a free key                    | Enterprise tiers, or self-hosting                     | No indexer cost, and the standard APIs (Esplora, rippled) can be self-hosted. Rate limits are low or unpublished.                                                                                                                      |

GoldRush (Covalent) and Ankr's Advanced API have the same shape as Moralis. They were not costed, because Alchemy's free tier and per-call price already cover the need.

**Recommendation: a hybrid with the smallest set of vendors.** EVM chains need an indexer, because no standard RPC lists an address's ERC-20 tokens. Alchemy is the cheapest well-run option, and one request reads five chains. Every other launch chain returns all of an address's holdings in one or two free calls. An indexer there would add cost and lock-in without adding coverage.

### 4.2 Provider per chain family

| Family             | Primary                                                                                                                 | Fallback                                                      | Key                                                     | Limits that matter                                                                                                        |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- | ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Solana             | Helius (unchanged)                                                                                                      | none (unchanged)                                              | `heliusApiKey` (exists)                                 | unchanged                                                                                                                 |
| EVM                | Alchemy `assets/tokens/by-address`                                                                                      | Exit plan only ([section 4.5](#45-lock-in-and-the-exit-plan)) | `alchemyApiKey`                                         | 2 addresses × 5 networks a request; 360 CU a request                                                                      |
| Bitcoin            | mempool.space Esplora API                                                                                               | Blockstream Esplora (same API)                                | none                                                    | Unpublished limits; HTTP 429 when exceeded. We throttle to 5 requests a second per host.                                  |
| Tron               | TronGrid `/v1/accounts/{address}`                                                                                       | Tronscan API (later, if needed)                               | `trongridApiKey`                                        | 15 requests a second per key. 100,000 a day on older accounts; new free accounts may get 10,000 a day (check at sign-up). |
| XRP Ledger         | `xrplcluster.com`                                                                                                       | `s1.ripple.com`, `s2.ripple.com`                              | none                                                    | Public, no SLA. Switch to a paid or own server if reads fail often.                                                       |
| Hyperliquid        | `api.hyperliquid.xyz/info`                                                                                              | none                                                          | none                                                    | Public, rate limited by weight                                                                                            |
| Dogecoin, Litecoin | Decided in W8.2: the Alchemy UTXO add-on in address mode, or litecoinspace.org (Esplora) plus a Dogecoin Blockbook host | the other option                                              | depends                                                 | depends                                                                                                                   |
| Cardano            | Blockfrost                                                                                                              | Koios (later)                                                 | `blockfrostProjectId`                                   | 50,000 requests a day, 10 a second                                                                                        |
| TON                | Toncenter API v3                                                                                                        | TonAPI                                                        | `toncenterApiKey` (from the @toncenter bot in Telegram) | 10 requests a second free                                                                                                 |
| Sui                | Sui GraphQL `graphql.mainnet.sui.io`                                                                                    | Alchemy Sui                                                   | none                                                    | Public. JSON-RPC is gone; do not use it.                                                                                  |
| Aptos              | Aptos Labs indexer GraphQL                                                                                              | Aptos fullnode REST                                           | `aptosApiKey` (Geomi)                                   | Low anonymous limits per IP; billed in CU with a key                                                                      |

### 4.3 Cost at OpenBudget's scale

Planning load, not a forecast: 10,000 wallets on the free plan and 2,000 on Plus. Half are EVM wallets reading three networks on average, a quarter are Bitcoin (half of those HD keys), and the rest are Solana, Tron and the XRP Ledger.

- **EVM (Alchemy):** about 150,000 scheduled reads a month on the free plan and 120,000 on Plus, plus about 20% manual refreshes. That is roughly 325,000 reads. Each read is one request when the wallet scans five or fewer networks, and the scheduled job packs two wallets into one request. That comes to 70 to 120 million CU a month, or **$20 to $50 a month** after the free 30 million. A wallet scanning all seven networks needs two requests, so the worst case is about $100.
- **Prices (CoinGecko Basic):** **$35 a month** for 100,000 calls. Both `/simple/price` and `/simple/token_price` take up to 515 ids or contracts a call. The hourly sweep needs one call per network with stale assets, which is about 15,000 calls a month.
- **Bitcoin (Esplora):** free. An HD read costs about one request per used address plus 40 for the gap. At the planning load that is over 100,000 requests a day, which is too many for a free public service. **The scale step**, once Esplora traffic passes about 20,000 requests a day: Mempool Enterprise, or a self-hosted Esplora (Bitcoin Core and electrs on a server with about 1 TB of disk). Both use the same client with a different base URL. The Alchemy UTXO add-on in address mode (20 CU a call) is the third option.
- **Tron, XRP Ledger, Hyperliquid, Sui:** free. **Cardano, TON, Aptos:** free tiers cover the later set at this load.

Total: about **$55 to $135 a month** before the Bitcoin scale step, which is the subscription revenue of three to seven Plus users. The main cost lever is how often wallets are read, not how often they are priced ([section 8.2](#82-reads-revaluations-and-cadence)).

### 4.4 Privacy

Wallet addresses are pseudonymous, but in OpenBudget's database they sit next to a person. They are personal data.

- **The server reads chains, not the device.** Vendors see OpenBudget's server address, shared by every user, not the user's IP.
- **Requests carry only what the endpoint needs:** the address, the network and our API key. No user id, email, entity name, wallet label or account name ever goes out.
- **Price services never see addresses.** CoinGecko and DefiLlama receive coin ids and token contracts only. This is a reason to keep pricing separate from chain reads.
- **HD keys never leave our server.** We derive Bitcoin addresses ourselves and query them one by one. An `xpub` sent to a vendor would show them every past and future address of the wallet. Querying derived addresses still lets one vendor see that a burst of addresses was read together, and the docs say so.
- **One EVM address read across chains is linkable by design.** It is one address.
- **Stored keys are sealed.** Descriptors are sealed with AES-256-GCM (`SecretBox`, the helper Plaid tokens use) in `scope=serverOnly` fields, and the client never receives them.
- **Logs and errors are clean.** Logs carry wallet ids, never full addresses or keys. Alchemy's key travels in the URL path, so provider clients never log a request URL or put one in an exception message. `lastSyncError` is shown to the user and holds plain words only.
- **Previews are rate limited.** The preview endpoint reads any address, so a signed-in user gets 20 previews an hour. That keeps OpenBudget from becoming a free portfolio API. The one-hour window is a row in PostgreSQL per user, spent by one atomic upsert, so restarts, deploys and concurrent requests cannot hand out a fresh 20.
- **The privacy notice lists every vendor** that receives addresses (W7.2). Deleting a wallet deletes our rows, but vendors keep their own request logs under their retention rules.

### 4.4.1 Vendors we send data to

OpenBudget sends a wallet's address, the network it is on and, where a vendor
requires one, our API key. Nothing else: no user id, entity id, email, wallet
label or account name. Price services receive asset ids and contracts only,
never addresses. This list matches [section 4.2](#42-provider-per-chain-family).

| Vendor                                                   | Chains                                                                                                                                                      | What is sent                                   | Status  | Docs                                                      |
| -------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------- | ------- | --------------------------------------------------------- |
| Helius                                                   | Solana                                                                                                                                                      | address, network, `heliusApiKey`               | in use  | https://docs.helius.dev/                                  |
| Alchemy                                                  | Ethereum, Base, Arbitrum One, OP Mainnet, Polygon PoS, BNB Smart Chain, Avalanche C-Chain; Sui (fallback); Dogecoin and Litecoin (UTXO add-on option, W8.2) | address, network, `alchemyApiKey`              | planned | https://docs.alchemy.com/                                 |
| mempool.space (Esplora)                                  | Bitcoin                                                                                                                                                     | address, network                               | in use  | https://mempool.space/docs/api                            |
| Blockstream (Esplora)                                    | Bitcoin (fallback)                                                                                                                                          | address, network                               | in use  | https://github.com/Blockstream/esplora/blob/master/API.md |
| TronGrid                                                 | Tron                                                                                                                                                        | address, network, `trongridApiKey`             | planned | https://developers.tron.network/docs/trongrid             |
| Tronscan (fallback)                                      | Tron                                                                                                                                                        | address, network                               | planned | https://tronscan.org/                                     |
| xrplcluster.com                                          | XRP Ledger                                                                                                                                                  | address, network                               | in use  | https://xrplcluster.com/                                  |
| Ripple public servers (`s1.ripple.com`, `s2.ripple.com`) | XRP Ledger (fallback)                                                                                                                                       | address, network                               | in use  | https://xrpl.org/                                         |
| Hyperliquid (`api.hyperliquid.xyz/info`)                 | Hyperliquid                                                                                                                                                 | address, network                               | planned | https://hyperliquid.gitbook.io/hyperliquid-docs           |
| litecoinspace.org (Esplora)                              | Litecoin (option, W8.2)                                                                                                                                     | address, network                               | planned | https://litecoinspace.org/                                |
| Dogecoin Blockbook host                                  | Dogecoin (option, W8.2)                                                                                                                                     | address, network                               | planned | https://github.com/trezor/blockbook                       |
| Blockfrost                                               | Cardano                                                                                                                                                     | address, network, `blockfrostProjectId`        | planned | https://docs.blockfrost.io/                               |
| Koios (fallback)                                         | Cardano                                                                                                                                                     | address, network                               | planned | https://koios.rest/                                       |
| Toncenter                                                | TON                                                                                                                                                         | address, network, `toncenterApiKey`            | planned | https://toncenter.com/api/v3/                             |
| TonAPI (fallback)                                        | TON                                                                                                                                                         | address, network                               | planned | https://tonapi.io/                                        |
| Sui GraphQL (`graphql.mainnet.sui.io`)                   | Sui                                                                                                                                                         | address, network                               | planned | https://docs.sui.io/                                      |
| Aptos Labs indexer                                       | Aptos                                                                                                                                                       | address, network, `aptosApiKey`                | planned | https://aptos.dev/                                        |
| Aptos fullnode REST                                      | Aptos (fallback)                                                                                                                                            | address, network                               | planned | https://aptos.dev/                                        |
| CoinGecko                                                | all chains (prices only)                                                                                                                                    | asset ids and token contracts, never addresses | in use  | https://docs.coingecko.com/                               |
| DefiLlama                                                | all chains (prices only)                                                                                                                                    | asset ids and token contracts, never addresses | in use  | https://defillama.com/docs/api                            |
| Jupiter                                                  | Solana (prices only)                                                                                                                                        | asset ids, never addresses                     | in use  | https://dev.jup.ag/                                       |
| Magic Eden                                               | Solana (prices only)                                                                                                                                        | asset ids, never addresses                     | in use  | https://docs.magiceden.io/                                |

Section 4.2 names no price vendors. CoinGecko, DefiLlama, Jupiter and Magic Eden are called by the price and Solana code today, so they are listed here.

### 4.5 Lock-in and the exit plan

The holdings model, asset identity and prices are ours. A vendor change replaces one provider class.

- **EVM:** Zerion (one request covers every chain and adds DeFi) or Moralis. As a last resort, any public RPC gives native balances (`eth_getBalance`), and Multicall3 `balanceOf` reads the catalogue's well-known tokens.
- **Bitcoin:** any Esplora host, a self-hosted one, or Alchemy's UTXO API.
- **Tron:** Tronscan's API. Alchemy's Tron HTTP API reads TRX but does not list TRC-20 holdings.
- **XRP Ledger:** any rippled or Clio server.
- **Prices:** CoinGecko and DefiLlama both take contract-address keys, so either can lead.

### 4.6 Secrets the owner creates

Each key is configured in `monosecret.toml` or via environment variables in the `HELIUS_API_KEY` pattern. A missing key turns its family off: `wallet.supportedNetworks` leaves it out, and the app hides it.

| Password key                    | Env fallback             | Needed from | Where                                                                 | Notes                                                                                                         |
| ------------------------------- | ------------------------ | ----------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `coingeckoProApiKey`            | `COINGECKO_PRO_API_KEY`  | W2.1        | CoinGecko API, **Basic plan or higher** (the commercial licence)      | Uses `pro-api.coingecko.com` and the `x-cg-pro-api-key` header.                                               |
| `coingeckoDemoApiKey`           | `COINGECKO_DEMO_API_KEY` | W2.1        | CoinGecko free Demo key, **development only** (no commercial licence) | Uses `api.coingecko.com` and `x-cg-demo-api-key`. The pro key wins when both are set.                         |
| `alchemyApiKey`                 | `ALCHEMY_API_KEY`        | W3.1        | One Alchemy app per environment, with the seven EVM networks enabled  | Set a monthly spend alert in the Alchemy dashboard.                                                           |
| `walletDescriptorEncryptionKey` | none                     | W4.2        | Generate 32 random bytes as base64 (`openssl rand -base64 32`)        | Seals HD descriptors. Losing or rotating it orphans sealed rows, so back it up with the other server secrets. |
| `trongridApiKey`                | `TRONGRID_API_KEY`       | W5.1        | trongrid.io                                                           | Sent as the `TRON-PRO-API-KEY` header.                                                                        |
| `blockfrostProjectId`           | `BLOCKFROST_PROJECT_ID`  | W8.3        | blockfrost.io, a Cardano mainnet project                              | Sent as the `project_id` header.                                                                              |
| `toncenterApiKey`               | `TONCENTER_API_KEY`      | W8.4        | The @toncenter bot in Telegram, mainnet                               | One key per network.                                                                                          |
| `aptosApiKey`                   | `APTOS_API_KEY`          | W8.6        | Geomi (formerly the Aptos Labs developer portal)                      | A bearer token.                                                                                               |

No key is needed for mempool.space, Blockstream Esplora, the XRP Ledger servers, DefiLlama, Hyperliquid or Sui GraphQL. The Dogecoin and Litecoin provider (W8.2) may add one.

## 5. Address input and validation

### 5.1 One parser, in core

A shared Rust parser would check input locally in the app and again before a server read. It would return one of three outcomes.

- `WalletAddressMatch`: one or more candidates. Each carries the `ChainFamily`, the networks it can be read on, the canonical form to store, the display form, and whether it is a single address or an HD key (with the key's script type).
- `WalletAddressRefused`: a reason the input must not be used ([section 5.3](#53-inputs-we-refuse)).
- `WalletAddressInvalid`: a short hint, such as "one character is wrong" when a checksum fails.

### 5.2 Per family

| Family      | Accepted input                                                                                                                                       | Check                                                                                                                              | Stored (canonical)                                                                                                  | Shown                  |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | ---------------------- |
| Bitcoin     | `1…` (P2PKH) and `3…` (P2SH), Base58Check. `bc1q…` (P2WPKH and P2WSH, bech32, BIP 173). `bc1p…` (P2TR, bech32m, BIP 350). `xpub`, `ypub`, `zpub`     | Base58Check checksum and version byte. The bech32 or bech32m checksum must match the witness version. The program length is valid. | bech32 lowercased; Base58 as entered; HD keys as `hd:` plus a fingerprint ([section 5.4](#54-extended-public-keys)) | Shortened, `bc1q…7x9d` |
| EVM         | `0x` and 40 hex digits                                                                                                                               | EIP-55: mixed case must match the Keccak-256 checksum. All-lower or all-upper input has no checksum and is accepted.               | lowercase                                                                                                           | EIP-55 checksummed     |
| Solana      | Base58 that decodes to 32 bytes                                                                                                                      | Length only. Solana addresses have no checksum. It must accept exactly what today's `_isSolanaAddress` accepts.                    | as entered                                                                                                          | as today               |
| Tron        | `T…` Base58Check (version `0x41`), or the 42-digit hex form starting `41`                                                                            | Base58Check checksum                                                                                                               | `T…`                                                                                                                | `T…`                   |
| XRP Ledger  | Classic `r…` (XRP Ledger Base58 alphabet). X-addresses `X…` with no tag                                                                              | Checksum. An X-address is decoded to its classic address and tag.                                                                  | classic `r…`                                                                                                        | classic                |
| Hyperliquid | The EVM form                                                                                                                                         | EVM rules                                                                                                                          | lowercase                                                                                                           | EIP-55                 |
| Dogecoin    | `D…` (P2PKH), `A…` and `9…` (P2SH); `dgub` keys                                                                                                      | Base58Check with Dogecoin versions                                                                                                 | as entered                                                                                                          | shortened              |
| Litecoin    | `L…`, `M…`, legacy `3…`, `ltc1…`; `Ltub` and `Mtub` keys                                                                                             | As Bitcoin, with Litecoin versions and the `ltc` prefix                                                                            | as Bitcoin                                                                                                          | shortened              |
| Cardano     | `addr1…` base and enterprise addresses, `stake1…` stake addresses (bech32 with no 90-character limit, CIP-19). Byron addresses are refused as legacy | bech32 checksum; the header byte must say mainnet                                                                                  | The stake address when the input has a stake part, otherwise the enterprise address                                 | `stake1…` shortened    |
| TON         | User-friendly 48 characters (`EQ…`, `UQ…`, base64 or base64url) or raw `0:` and 64 hex digits                                                        | CRC16-XMODEM on the friendly form. The testnet flag is refused.                                                                    | Raw `0:<hex>` lowercase                                                                                             | Non-bounceable `UQ…`   |
| Sui, Aptos  | `0x` and up to 64 hex digits                                                                                                                         | None exists                                                                                                                        | `0x` and 64 hex digits, zero-padded, lowercase                                                                      | shortened              |

Version bytes for extended keys come from SLIP-0132. Each test file cites its vectors' source: the BIP 173 and BIP 350 valid and invalid lists, the EIP-55 examples, and BIP 32, 49, 84 and 86 for keys.

### 5.3 Inputs we refuse

The app refuses these before anything leaves the device. The server refuses them again and never logs the input.

- **Private keys and recovery phrases.** These are a run of 12, 15, 18, 21 or 24 words; WIF keys (`5…`, `K…`, `L…`); `xprv`, `yprv` and `zprv`; 64 hex digits without `0x` (the form EVM wallets export); a Base58 string that decodes to 64 bytes, or a JSON array of 64 numbers (Solana secret keys). The message: "That's a private key. OpenBudget never needs it. Clear it, and don't share it with anyone." The field clears itself.
- **`0x` followed by 64 hex digits, until Sui or Aptos lands.** It may be a private key. From W8.5 onwards, the app asks "Is this a Sui or Aptos address?" and reminds the user that a key exported from an Ethereum wallet looks the same.
- **Testnet forms** (`tb1…`, `m…`, `n…`, `2…`, `tpub`, `vpub`, testnet TON and X-addresses). OpenBudget values mainnet assets only. `solanaDevnet` stays available in development builds, as today.
- **Multisig keys** (`Ypub`, `Zpub`). A multisig wallet needs every co-signer's key. This is later.
- **Exchange deposit addresses.** An XRP Ledger X-address with a tag points into an exchange's account, whose balance belongs to the exchange, so it is refused. A classic XRP Ledger account with the RequireDest flag set gets a preview warning and needs an explicit "This is my own account" before it connects.

### 5.4 Extended public keys

- **To a descriptor.** A `zpub` becomes `wpkh(xpub…/<0;1>/*)` and a `ypub` becomes `sh(wpkh(xpub…/<0;1>/*))`, using BIP 380 and 386 descriptors with BIP 389 multipath, with the key's version bytes set to `xpub`. A bare `xpub` is ambiguous: Ledger Live, for one, exports native SegWit accounts as `xpub`. The server derives receive addresses 0 to 19 for `pkh`, `sh(wpkh)`, `wpkh` and `tr` (BIP 86), and keeps the types with history. If none has history, it asks the user, defaulting to native SegWit. If two do, which is rare, it asks the user to pick one and to add the other as a second wallet.
- **Derivation.** The server would derive public receive and change addresses from the account-level extended public key.
- **Gap limit: 20 on both chains,** as BIP 44 specifies. Each read derives the receive and change chains from index 0, and stops each chain after 20 unused addresses in a row. The balance is the sum over all used addresses. A read costs one request per used address plus 40.
- **Storage.** The descriptor is sealed into `descriptorCiphertext` and `descriptorNonce` (server-only). `address` holds `hd:` and the first 40 hex digits of SHA-256 of the canonical descriptor. That makes the same key added twice the same wallet, without the key stored in clear. The default account name carries the key type ("Bitcoin wallet, zpub"). The key is never sent back to the app.
- **Later:** a pasted single-key descriptor (Sparrow and Bitcoin Core export them), multisig, and a configurable gap limit.

### 5.5 One EVM address, many chains

1. The parser recognises an EVM address. The app calls `wallet.preview`, and the server reads every supported EVM network (two Alchemy requests).
2. The picker shows one stamp per network with what was found there: "Ethereum $1,240", "Base $310", "Arbitrum: nothing". Networks with any priced holding start selected. If nothing is found anywhere, Ethereum is selected.
3. The selection is stored in `wallet.scanNetworks`, and each read covers only those networks. In wallet settings, "Look for assets on other chains" runs the preview again and offers any newly found networks.

Each new network the user selects adds to read cost (five networks fit one request), and spam-only chains clutter the view. That is why the wallet keeps a selection instead of always reading everything.

### 5.6 Ambiguous input

When the parser returns several candidates, the preview reads each one and the app asks, with whichever has activity selected. The cases:

- Sui or Aptos (`0x` and 64 hex digits).
- Bitcoin or Litecoin (legacy `3…`).
- A bare `xpub`'s script type ([section 5.4](#54-extended-public-keys)).

### 5.7 Names: ENS, SNS and others

**Out at launch.** Users copy addresses from their wallet app, and each name system is its own integration: ENS (with off-chain CCIP-Read names such as `base.eth`), SNS, TON DNS, SuiNS, Aptos Names and Unstoppable. A name can also be pointed elsewhere, so a net worth that silently followed a name could change without the user doing anything.

ENS comes first if asked: resolve once at input through the ENS Universal Resolver over Alchemy, store the address, and keep the name as the wallet's label.

## 6. Prices, spam and staleness

### 6.1 Sources

- **Every chain except Solana: CoinGecko first.**
  - Native coins are priced by coin id through `/simple/price`, for example `bitcoin`, `ethereum`, `binancecoin`, `avalanche-2`, `polygon-ecosystem-token`, `tron`, `ripple` and `hyperliquid`.
  - Tokens are priced by platform and contract through `/simple/token_price/{platform}`, for example `ethereum`, `base`, `arbitrum-one`, `optimistic-ethereum`, `polygon-pos`, `binance-smart-chain`, `avalanche` and `tron`.
  - Both endpoints take up to 515 ids or contracts a call. W2.1 pins every id from `/coins/list` and `/asset_platforms` into the core chain catalogue. The ids above are the expected ones, not yet checked.
- **Fallback: DefiLlama.** `coins.llama.fi/prices/current/{coins}` takes comma-separated `chain:address` and `coingecko:{id}` keys and needs no key. Each result carries a `confidence` from 0 to 1. A DefiLlama price counts only at confidence 0.9 or more, a constant that W2.1 tunes against recorded samples. DefiLlama prices long-tail tokens from on-chain pools, which is why the spam rules treat a DefiLlama-only price with care.
- **Solana: unchanged** (Helius `priceInfo`, then Jupiter, then Magic Eden for NFTs).
- **Never price by symbol.** Anyone can name a token "USDC". A price key is always a pinned native id or a network and contract.
- **No hard-coded stablecoin price.** A depeg must show.

`asset_price` stays the shared price cache, keyed on `(network, assetId)` with a 15-minute expiry. One price fetch serves every user who holds that asset.

### 6.2 PriceSource, PriceQuality and Confidence

`PriceSource` gains `coingecko` and `defillama`. The enum is stored by name, so this needs no migration.

| Situation                                            | `priceQuality` | `priceConfidence` | Counted                        |
| ---------------------------------------------------- | -------------- | ----------------- | ------------------------------ |
| CoinGecko quote, fresh or inside the 15-minute cache | `live`         | `high`            | yes                            |
| DefiLlama quote with confidence of at least 0.9      | `live`         | `medium`          | yes, subject to the spam rules |
| Helius total-only quote (Solana, today)              | `derived`      | `medium`          | yes                            |
| No fresh quote; the last price is at most 7 days old | `cached`       | `low`             | yes, with an "old price" chip  |
| No quote, or the last price is more than 7 days old  | `unpriced`     | none              | no                             |

The 7-day limit is new for Solana too. Today a cached Solana price counts forever.

### 6.3 Spam and scam filtering

`WalletSpamClassifier` is a pure server class in `wallets/`. It runs on every read, for every chain including Solana, after prices are resolved. It sets `spamVerdict` to `suspected` when any of these rules hits:

1. **Bait in the name or symbol:** a URL or domain, words such as "claim", "reward", "visit", "airdrop" or "voucher", or zero-width or look-alike characters (for example Cyrillic letters standing in for Latin ones). The word list lives in code, with tests.
2. **Impersonation:** after folding look-alike characters, the symbol matches a catalogue asset (USDT, USDC, DAI, ETH, WETH, BTC, WBTC, SOL, TRX, XRP, BNB, POL, AVAX), but the contract is not that asset's canonical contract on that network. The core catalogue lists the canonical contracts.
3. **An unlisted outlier:** the asset has no CoinGecko price, only a DefiLlama or Jupiter one, and its value is more than both $1,000 and half of the wallet's priced total. Scam tokens with thin, manipulated pools look exactly like this.
4. **A provider's spam flag,** where the provider has one (Alchemy's NFT spam classification, when EVM NFTs come).

These are never suspected: native coins, and the catalogue's canonical assets on their canonical contracts.

**The user wins.** `hiddenByUser` and `allowedByUser` survive every sync. The classifier only moves a holding between `clean` and `suspected`. A wallet's valuation sums the `valueMinor` of priced holdings whose verdict is `clean` or `allowedByUser`.

### 6.4 Unpriced assets and staleness in net worth

- **Unpriced, suspected and hidden holdings** collapse into one "Hidden" group at the bottom of the wallet's holdings, with counts: "14 hidden: 9 without a price, 5 suspected spam". Each one can be shown or hidden.
- **The coverage line** reuses `valuationCoverageRatio`: "38 of 41 assets priced".
- **Every read and every hourly revaluation** upserts today's `account_valuation` for the wallet's account, so the valuation date stays current while the job runs. Staleness the user should know about comes from two places:
  - **Amounts.** When a network's `lastReadAt` is older than twice the plan's read cadence, its section says "amounts from 3 days ago".
  - **Prices.** Price-quality chips mark old prices ([section 6.2](#62-pricesource-pricequality-and-confidence)).
  - **A stopped job.** Net worth already returns each valuation account's `valuationDate` (`NetWorthAccountRow`). A date more than 2 days old means the hourly job itself has stopped, and the app says "valued 3 days ago".
- **Partly read wallets.** When a network cannot be read, its holdings keep their last quantities and are re-priced from the cache. They count under the 7-day rule, and the app names the network that failed ([section 8.3](#83-partial-failure-and-what-the-user-sees)).

## 7. Schema

### 7.1 The migration

All wallet tables are defined natively in `crates/openbudget-db/src/billing_wallets.rs` via `#[leptoskit_db::table]`. Enum values are stored by name, so adding values never needs a migration.

### 7.2 Asset identity

The `assetId` of a token is the asset's own id on its network, in canonical form. The native coin is always `native`.

| Family                      | `native` is                                                 | Token `assetId`                                                                                     | Decimals                                                              |
| --------------------------- | ----------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| Solana                      | SOL (9)                                                     | Mint, Base58 (as today)                                                                             | The provider's (as today)                                             |
| EVM                         | ETH (18) on Ethereum, Base, Arbitrum and OP; POL; BNB; AVAX | ERC-20 contract, lowercase `0x…`                                                                    | Token metadata                                                        |
| Bitcoin, Litecoin, Dogecoin | BTC, LTC, DOGE (8)                                          | none                                                                                                | 8                                                                     |
| Tron                        | TRX (6, sun)                                                | TRC-20 contract `T…`; TRC-10 as `trc10:<tokenId>`                                                   | `decimals()` for TRC-20; precision for TRC-10                         |
| XRP Ledger                  | XRP (6, drops)                                              | `<currency>.<issuer>`: a 3-letter code or 40 hex digits, and the issuer's `r…`                      | Fixed at 15. Amounts below 10^-15 round down and are dropped as dust. |
| Hyperliquid                 | HYPE                                                        | `spot:<tokenIndex>`                                                                                 | The token's wei decimals                                              |
| Cardano                     | ADA (6, lovelace)                                           | Unit: policy id and hex asset name                                                                  | Registry `decimals`, default 0                                        |
| TON                         | TON (9, nanotons)                                           | Jetton master, raw `0:<hex>`                                                                        | Jetton metadata, default 9                                            |
| Sui                         | SUI (9, MIST)                                               | Coin type `0x<64 hex>::module::NAME`, with the address part padded                                  | Coin metadata                                                         |
| Aptos                       | APT (8, octas)                                              | Fungible asset metadata address `0x<64 hex>`, or the legacy coin type when there is no paired asset | Metadata                                                              |

`quantityRaw` and `decimals` keep their meaning: integer base units, with 0 to 36 decimals, validated by `_requireHoldingQuantity` as today. Nothing sums quantities across networks. Each network's USDC is its own holding, and only `valueMinor` adds up.

## 8. Sync

### 8.1 The provider seam

`WalletProviderSnapshot` gains `readNetworks`, `failedNetworks` (a network mapped to a plain-words reason) and `historyCursors`. Each `WalletProviderHolding` gains `network` and `position`. A `WalletProviderRegistry` maps each `ChainFamily` to a factory that is given the session. It replaces today's single Helius factory, and its test override stays. Every network call still happens before the transaction opens.

Providers throw `WalletProviderException` with a message fit to show the user. A transport error is caught and rewrapped ("Alchemy could not be reached (HTTP 503).") so that no URL, key or address reaches `lastSyncError` or the logs.

**Commit changes:**

- Holdings are replaced only for `readNetworks`. A failed network's holdings keep their quantities and are re-priced from the cache.
- `wallet_network_state` is upserted per network: success sets `lastReadAt` and clears `lastError`, and failure sets `lastError`.
- The classifier runs, and the valuation sums counted holdings ([section 6.3](#63-spam-and-scam-filtering)).
- `syncStatus` is `synced` when at least one network was read, and `failed` (with the last facts kept, as today) when none was.

```mermaid
flowchart LR
  App -->|preview, connect, sync| WalletEndpoint --> WalletService
  WalletService -->|before the transaction| Registry
  Registry --> Helius[Solana: Helius]
  Registry --> Alchemy[EVM: Alchemy]
  Registry --> Esplora[Bitcoin: Esplora]
  Registry --> TronGrid[Tron: TronGrid]
  Registry --> XRPL[XRP Ledger servers]
  WalletService --> PriceService
  PriceService --> CoinGecko --> DefiLlama
  WalletService -->|one transaction| Commit[holdings, network states, valuation]
  Commit --> NetWorth[net worth]
```

### 8.2 Reads, revaluations and cadence

A **read** calls the chain for quantities, then prices them. A **revaluation** re-prices stored quantities from `asset_price` and upserts today's valuation, with no chain calls. Quantities change only when the user transacts, but prices change all the time, so reads can be rare and revaluations frequent.

| Trigger              | What runs                                                                         | Limit                                                                                             |
| -------------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Connect              | read                                                                              | Previews: 20 an hour per user                                                                     |
| Pull to refresh      | read                                                                              | At most once every 5 minutes per wallet. A sooner call returns the last result, marked as recent. |
| Scheduled, free plan | read every 24 hours                                                               | Oldest first, spread over the hour with jitter                                                    |
| Scheduled, Plus      | read every 6 hours                                                                | The owner's plan comes from `EntitlementService.activeFor`                                        |
| Hourly, every wallet | price sweep for stale held assets, then revaluation of wallets not read this hour | One CoinGecko call per network with stale assets (up to 515 each)                                 |

Scheduled reads and manual syncs would use the same account-then-wallet lock order.

### 8.3 Partial failure and what the user sees

| State          | Cause                | The user sees                                                                               | Net worth                    |
| -------------- | -------------------- | ------------------------------------------------------------------------------------------- | ---------------------------- |
| Reading        | First read pending   | "Reading Ethereum, Base and Arbitrum…"                                                      | nothing yet                  |
| Up to date     | Every network read   | "Read 5 minutes ago"                                                                        | today's value                |
| Partly read    | Some networks failed | On the failed network's section: "Base couldn't be read. Showing amounts from 2 hours ago." | counted, with cached prices  |
| Couldn't read  | Every network failed | "Couldn't reach Bitcoin. Your figures from Tuesday still count." and a retry                | the last committed valuation |
| Old price      | `cached`             | An "old price" tone chip: "price from 3 days ago"                                           | counted for up to 7 days     |
| No price       | `unpriced`           | In the Hidden group                                                                         | not counted                  |
| Suspected spam | Classifier           | In the Hidden group, with "Show"                                                            | not counted                  |
| Bad input      | Parser               | An inline field message                                                                     | n/a                          |

### 8.4 Transaction history and tax

**New chains launch holdings-only.** Net worth needs only holdings. History roughly doubles the provider work and cost for each chain. The tax lot engine (`tax-jurisdictions.md` C7) and wallets-into-tax (C9) define what history must carry, so parsing history before they exist risks rework. Solana keeps its history and its current FIFO estimate unchanged. New chains' holdings have no cost basis, and the app says "cost unknown".

**History order (milestone W9, after C7):**

1. EVM: Alchemy `alchemy_getAssetTransfers` per network (120 CU a page; external, internal and ERC-20 categories).
2. Bitcoin: Esplora `/address/:address/txs` for every used address. For HD wallets, the own-address set identifies change and self-transfers.
3. Tron: TronGrid account transactions and TRC-20 transfers.
4. XRP Ledger: `account_tx` with its marker.
5. The later chains, in the order of [section 3.2](#32-later-set-in-build-order).

**What history rows carry:**

- One `wallet_transaction` per network and transaction.
- Movements, written into `tokenTransfersJson` in the shape the existing decoder reads: `mint` (the `assetId`), `fromUserAccount`, `toUserAccount` and `tokenAmount` (raw base units, as a string).
- The fee, as a movement of the native coin to `fee`.
- The per-network position, in `wallet_network_state.historyCursor`.

**Self-transfers and bridges.** C9 says a transfer between the user's own wallets is not a disposal. Multiple chains add three cases:

- the same EVM address on two networks is the same owner;
- an HD wallet's derived addresses are one owner;
- a bridge is an outflow on one network followed by an inflow of the same asset on another, within 24 hours, to the same owner. It is marked a likely self-transfer, with a caveat.

**Historical prices** for acquisitions come from W9.6. CoinGecko Basic keeps 2 years of history, and Analyst ($129 a month) goes back to 2013. DefiLlama's historical endpoint is free.

## 9. App

Design direction for the shared LeptosKit app. See [branding](branding.md).

### 9.1 Add a wallet

- **The entry point.** The add-account screen's "Connect wallet" button with the Solana icon becomes "Add a crypto wallet" with the `wallet` icon.
- **One paste field** (`ObTextField`): "Paste an address or extended public key." The core parser runs as the user types. Under the field, the detected chain lands as a **chain stamp**: a perforated postage stamp lettered in Skribble Mono ("BITCOIN · ZPUB", "ETHEREUM + 6"), in its family's spot ink.
- Chain stamps use a consistent colour for each family and always include its name.
- **The EVM picker** is a wrap of stamps. Found networks are inked, with their value in tabular Skribble figures; empty ones are outlines. Tap to toggle, then "Add wallet". The same layout asks the Sui-or-Aptos and script-type questions ([section 5.6](#56-ambiguous-input)).
- **Refusals** use `ObStatePanel` in the overspent tone, with the plain words from [section 5.3](#53-inputs-we-refuse).
- **The app passes a localised `accountName`** ("Ethereum wallet (0xAb…12cD)", "Bitcoin wallet, zpub"), so server-made names stay a fallback.
- **Success** stamps an `ObPostmark` ("ADDED"), as other finished actions do.

### 9.2 Holdings, grouped by chain

- A wallet account's detail screen shows one `ObSectionHeader` per network. Each header has the chain stamp, the subtotal, and "read 2 hours ago" from `wallet_network_state`.
- Rows keep `_HoldingTile`: quantity, value and cost. Staked and unclaimed positions sit under their asset with an `ObToneChip` ("Staked", "Rewards"). Old prices get the underfunded tone ("price from 3 days ago").
- The Hidden group is collapsed at the bottom with its counts. Each row has Show and Hide.
- A failed network shows its plain-words reason in that network's section.
- `_WalletHoldingsSection` becomes a `HookConsumerWidget`, as the repository rule requires.

### 9.3 Net worth by chain and by asset

- A **Crypto** section on the net worth screen draws one overprint bar: the chains stacked in their spot inks, with the teal second print off-register, as the mark does. The rows below list each chain with its value in the reporting currency and its share.
- A toggle switches to **by asset**. Natives and the catalogue's canonical tokens merge across networks (all USDC is one row). Everything else is one row per network and asset. The top eight are shown, then "Other".
- Figures come from a new server call, `report.cryptoBreakdown(entityId, grouping)`. It sums counted `valueMinor` across the entity's wallet holdings and converts them with the FX the net worth report uses, as of today.

## 11. Owner decisions

Each decision has a recommended default, which the build follows unless the owner says otherwise.

| #  | Decision                                            | Recommended default                                                                                                                                                                      |
| -- | --------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D1 | Which chains, in what order                         | Launch: Solana, Bitcoin, the EVM seven, Tron, the XRP Ledger. Later: Hyperliquid, Dogecoin and Litecoin, Cardano, TON, Sui, Aptos.                                                       |
| D2 | Pay for CoinGecko                                   | **Yes, Basic at $35 a month,** for the commercial licence the free Demo key lacks. A Demo key for development only.                                                                      |
| D3 | Alchemy for EVM                                     | **Yes**, pay as you go after the free 30 million CU, with a dashboard spend alert at $100 a month.                                                                                       |
| D4 | Send Bitcoin `xpub`s to a vendor for one-call reads | **No.** Derive addresses on our server. When Esplora traffic grows, the scale step is a paid or self-hosted Esplora, not an `xpub` API.                                                  |
| D5 | Refresh cadence                                     | **Free plan: read every 24 hours. Plus: every 6 hours. Everyone: revalued hourly and refreshed on demand.** No wallet cap on the free plan; revisit if vendor spend passes $200 a month. |
| D6 | ENS and other names                                 | **Out at launch.** ENS first if users ask.                                                                                                                                               |
| D7 | History for new chains                              | **Holdings-only at launch.** History (W9) after the tax lot engine.                                                                                                                      |
| D8 | A 7-day limit on cached prices, Solana included     | **Yes.** An 8-day-old price is not a value.                                                                                                                                              |
| D9 | DeFi positions                                      | **Later**, through Zerion when users ask ($149 a month).                                                                                                                                 |

## 12. Risks

- **Vendor terms move.** Every price and limit here was checked on 13 November 2026, and some sources disagreed: TronGrid's free daily quota, and the rate limits on CoinGecko's free plan. Re-check at sign-up, and keep the exit paths in [section 4.5](#45-lock-in-and-the-exit-plan) real.
- **Chain APIs churn.** Sui switched off JSON-RPC in October 2026, and Dune Sim is shutting down. Recorded fixtures catch shape changes in review. A provider failure shows as a partly read wallet, not as a wrong number.
- **Free public infrastructure has no SLA.** That covers mempool.space, the XRP Ledger servers and Sui GraphQL. Fallback hosts and the cached-price rule keep figures standing for 7 days.
- **Spam rules will misfire both ways.** The user's Show and Hide always win, and rule changes ship with recorded cases.
- **Exchange-held addresses inflate net worth.** Preview warns where the chain lets us tell (XRP Ledger tags and RequireDest). Elsewhere it shows the value before connecting, so a surprising figure is visible.
- **Linkability.** One vendor sees which addresses we read together. The privacy notice says so ([section 4.4](#44-privacy)).
- **Tax correctness depends on complete history.** Bridges, internal EVM transfers and Bitcoin change are where gains go wrong. W9 marks uncertain rows with caveats, as C9 requires, and never guesses.

## 13. Sources

Checked 13 November 2026. No personal data was used in any search.

- Alchemy: [Tokens By Wallet](https://www.alchemy.com/docs/data/portfolio-apis/portfolio-api-endpoints/portfolio-api-endpoints/get-tokens-by-address), [compute unit costs](https://www.alchemy.com/docs/reference/compute-unit-costs), [UTXO chains](https://www.alchemy.com/blog/how-to-build-on-utxo-chains), [pricing overview](https://nownodes.io/blog/what-is-alchemy-an-overview-of-the-blockchain-rpc-provider/).
- Zerion: [API plans](https://zerion.io/api), [migrating from Dune Sim](https://zerion.io/blog/migrating-from-dune-sim-to-zerion-api/).
- Moralis: [pricing](https://moralis.com/pricing/).
- CoinGecko: [token price by contract (515 per call)](https://docs.coingecko.com/reference/simple-token-price), [price by ids](https://docs.coingecko.com/reference/simple-price), [plan comparison](https://www.spark.money/tools/crypto-api-pricing-comparison).
- DefiLlama: [coins API overview](https://dev.to/moonsoon69/7-best-defi-apis-for-real-time-price-feeds-578b).
- mempool.space: [REST API](https://mempool.space/docs/api/rest).
- TronGrid: [rate limits](https://boltrpc.io/blog/trongrid-rate-limits), [account info](https://developers.tron.network/reference/get-account-info-by-address).
- TON: [Toncenter rate limits](https://docs.ton.org/api/rate-limit), [TonAPI plans](https://tonapi.io/).
- Blockfrost: [plans and billing](https://blockfrost.dev/overview/plans-and-billing).
- Sui: [JSON-RPC migration guide](https://docs.sui.io/develop/accessing-data/json-rpc-migration).
- Aptos: [APIs and Geomi keys](https://aptos.dev/build/apis), [indexer reference](https://aptos.dev/build/indexer/indexer-api/indexer-reference).
- Market ranks: [TickerVS rankings, 1 November 2026](https://tickervs.com/rankings/crypto/largest-by-market-cap), [CoinDCX top 10, 13 November 2026](https://coindcx.com/blog/crypto-highlights/top-10-cryptos-to-invest).
- Standards: BIP 32, 44, 49, 84, 86, 173, 350, 380, 386 and 389; SLIP-0132; EIP-55; CIP-19; XLS-5 (X-addresses).
