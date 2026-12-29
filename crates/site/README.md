# Public website

Static landing, policy and support pages, built from the repository root. They
are not published anywhere: [openbudget.fun](https://openbudget.fun) is served by
the app server, which has its own landing page at `/` and its own `/privacy`,
`/support` and `/delete-account` pages. It has no `/terms` page yet.

```sh
cargo test --locked -p openbudget-site
cargo run --locked -p openbudget-site
```

To publish them, serve the contents of `target/site/` as static assets on
Cloudflare Workers with automatic trailing slashes and `404-page` handling,
and keep `_headers` in the asset root. Canonical links, the sitemap and
`robots.txt` name `openbudget.fun`, so choose how they share that address with
the app first.

[main.rs](src/main.rs) uses LeptosKit to render complete HTML documents
and generate the sitemap. Keep the published paths `/privacy`, `/terms`,
`/support` and `/delete-account` stable. Update the review date alongside
policy changes in [legal.rs](src/legal.rs).

[home.rs](src/home.rs) holds the download links. Set each URL when the
corresponding build becomes available. [desk.rs](src/desk.rs) renders the
budget example and embeds its currency data for [site.js](public/site.js).
The page and example remain readable with JavaScript disabled.
