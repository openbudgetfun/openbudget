---
openbudget_app: feat
---

# Watch wallets from the file door in the Rust app

- **Client.** `openbudget-serverpod-client` gains typed `wallet` calls: `wallet_supported_networks`, `preview_wallet`, `connect_wallet`, `list_wallets`, `wallet_for_account`, `sync_wallet`, `list_wallet_holdings`, `list_wallet_network_states` and `disconnect_wallet`. It also adds `ServerException::WalletPreviewRateLimited`. A network name the client does not know reads as `WalletNetwork::Unknown`, so it never fails the payload.
- **Recognition.** `services::wallet_address` recognises Solana, Bitcoin (Base58Check, Bech32 and Bech32m), XRP Ledger (classic and X-address), EVM (EIP-55 when mixed case) and Tron addresses. Every check runs locally and follows the server's `WalletAddressParser`. Recovery phrases, private keys and 32-byte hex values become `Recognition::Secret`, which keeps only their kind. Typos, testnet addresses, extended public keys and tagged X-addresses become `Unusable::Address`.
- **Door.** `components::intake::wallet` adds the lookup:
  - It asks `supportedNetworks` first. A chain with no reader, or one without its key, is never previewed.
  - It then checks `list` for an address the budget already watches, and only then calls `preview`.
  - It shows each state: looking, found, empty, already watched, not set up, offline, unreachable, rate limited, unreadable, adding and add failed.
  - Opening the door from Watch a wallet focuses an address field. The field clears a secret on the change that brought it, and looks up a whole pasted address at once.
- **Wallet account.** `account_register::wallet` replaces the register for `crypto`/`valuations` accounts. It shows the total, converted with `fx_quote` when a rate exists and named in USD when none does, holdings with exact quantities, missing-price and old-price markers, Read again (`sync`), the address (shortened, in full on demand, copyable on the web) and Stop watching (`disconnect` with `deleteAccount`).
- **Ways in.** Pasting an address anywhere the file door listens, Watch a wallet in the sidebar, on the Accounts overview and in the phone Add transaction sheet, and the file door's own Choose step on a phone. The wallet account reads its budget with `entity` when the session has not seen it yet, so a wallet opened straight from its address still converts to the budget's currency.
- **Grouping.** The sidebar and the Accounts overview list watched wallets in their own group, marked as outside the budget, so their value no longer joins a currency subtotal.
- **Icons.** Adds the Skribble icons `Wallet`, `Refresh` and `Copy` (`Copy` is web only).
