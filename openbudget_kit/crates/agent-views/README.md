# Agent views

Create one `ReplyView` per reply and source entity and retain it as that reply streams. Clones share the same local state. Upstream retains an input only while its `Var` initial value remains unchanged; changing that declaration resets the input. Create a fresh instance for every other reply, even when the entity is the same. Pass `data.envelopes` to `Envelopes::from_json`; update the same reply with `set_envelopes`. Use `Envelopes::empty()` for a question that shows no rows. `render` returns diagnostics and the partial flag; `view` follows reactive source text. The caller owns the plain-text fallback and should display it when data is invalid or the document cannot be displayed. Choose `Widgets` for the installed shell.

`on_ask` registers the only action the app accepts: a button named `ask`. Its `value` becomes the reader's next message; every other action and value is ignored. A document may ask, never write. Give each answer its own `<Button action="ask" value="…">` so the value is fixed and readable. Do not make a `<Choice>` drive one submit button: upstream reads a button's `value` when the document renders, so the submit would send the starting choice, not the one the reader picked. Local controls such as `<Slider>` and `<Stepper>` still update charts and text in place.

The generated `docs/agent-views/reference.md` is the upstream registry reference. Add these application rules to model instructions alongside it; they take precedence over its generic money examples:

- The only application binding is `envelopes`, a list of records. `id`, `name`, selected `*Minor` decimal strings and corresponding server-formatted `*Display` strings are available. Selected fields may be absent. Use the display strings for authoritative amounts, never `money()` or `format="money"`, which assume dollars. Do not add amounts across currencies.
- For a chart or a local hypothetical, a selected `*MinorChart` is a number in minor units only if that integer is exactly representable; it is absent otherwise. Chart labels and surrounding text must name the currency and unit. Formulas use floating point and hypothetical results are estimates, never authoritative balances. Bound every input and label it. Do not suggest that controls save changes.
- Authoritative data must also be shown independently of the model document. The caller validates the wire envelope, selection, currency, entity and text fallback, and decides when to show a fallback. This crate validates the bounded row values, not the surrounding wire object or its provenance.

Regenerate the canonical reference after changing the registry:

```sh
mbx run --manifest-path openbudget_kit/crates/agent-views/Cargo.toml --example reference > docs/agent-views/reference.md
```
