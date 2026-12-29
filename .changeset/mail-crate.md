---
openbudget: feat
---

# Lay out every email in `crates/mail`

`openbudget-mail` renders every email with `leptoskit_email` and has no database, so its tests build without the server. `cargo run -p openbudget-mail --example gallery` writes all of them to one page with invented data. The logos are `assets/email-lockup.png` and `assets/email-lockup-night.png`; emails already sent keep loading them, so neither may be renamed or removed.
