# Public website

Build [openbudget.app](https://openbudget.app) from the repository root.

```sh
cargo test --locked -p openbudget-site
cargo run --locked -p openbudget-site
```

Publish the contents of `target/site/` as static assets on Cloudflare
Workers with automatic trailing slashes and `404-page` handling. Keep
`_headers` in the asset root. The budgeting app runs separately at
[app.openbudget.app](https://app.openbudget.app).

[main.rs](src/main.rs) uses LeptosKit to render complete HTML documents
and generate the sitemap. Keep the published paths `/privacy`, `/terms`,
`/support` and `/delete-account` stable. Update the review date alongside
policy changes in [legal.rs](src/legal.rs).

[home.rs](src/home.rs) holds the download links. Set each URL when the
corresponding build becomes available. [desk.rs](src/desk.rs) renders the
budget example and embeds its currency data for [site.js](public/site.js).
The page and example remain readable with JavaScript disabled.
