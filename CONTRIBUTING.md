# Contributing to TableBill

Thank you for helping! TableBill is used to take real money in real restaurants, so we value **reliability over features**.

## Ways to help

- **Report bugs** with clear steps (see the issue template).
- **Report printers.** Tell us which printer models work or don't, with a photo of the test page.
- **Improve the docs**, translate them, or tidy the wording on screens. Use plain words a busy cashier understands.
- **Build an extension** (payment gateway, WhatsApp, accounting…). See [docs/EXTENDING.md](docs/EXTENDING.md). Most new integrations belong in extensions, not in the core.
- **Code.** Look for issues labelled `good first issue`.

## Before you write code

- For anything bigger than a small fix, **open an issue first** so we can agree on the design.
- Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), especially *Rules worth knowing*.
- Keep changes small and focused, with one topic per pull request.

## Set up

See *Build from source* in the README. Then:

```bash
cargo test -p tablebill-core -p tablebill-server   # must pass
cargo fmt --all && cargo clippy --workspace -- -D warnings
npm run build --prefix ui && npm run check --prefix ui
```

## Standards

- **Money in paise (integers)**, percentages in basis points. Add tests for any change to bill maths.
- **Every new action goes through `Store`**, with a permission check and an audit entry.
- **Database changes** are new migrations only.
- **Screens** use only the CSS variables in `ui/src/styles.css`, so they look right in all three looks and in dark mode. Check them on a narrow phone width too.
- **Words on screen** are short and plain. Say what happened and what to do next.
- **No new network calls** in the core without discussion: TableBill must work fully offline.
- **No telemetry or tracking**, ever.

## Licence

By contributing you agree your contribution is licensed under the [Apache License 2.0](LICENSE), the same as the project.
