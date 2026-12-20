---
openbudget: feat
---

# Read-only wallets run on the native backend

Watching a blockchain address now runs fully on the native server: connect, preview, read again, scan networks, network states, holdings with spam verdicts, transactions with category, tags and memo, tax-year summaries and stop watching. Solana (Helius), Bitcoin (Esplora) and the XRP Ledger have readers; prices come from CoinGecko and DefiLlama with asset ids only, never an address. A server with no reader key refuses the read and changes nothing. Bitcoin extended public keys are sealed at rest. An hourly job reads free-plan wallets once a day and revalues the rest from one price sweep. In the app, a holding can be hidden from a wallet's value or counted again, and hidden holdings can be listed.
