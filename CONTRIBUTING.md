# Contributing to Acoro

Thank you for helping. Acoro is early, so open an issue before a large change and describe the problem first.

## Sign-off

Every commit needs a sign-off under the [Developer Certificate of Origin](https://developercertificate.org). It states that you wrote the change or have the right to submit it under the project's licenses. You keep the copyright of your work.

```sh
git commit -s
```

By signing off, you also extend the application store commitment in [COPYING.APPSTORE.md](COPYING.APPSTORE.md) to your contribution.

## Before a pull request

- Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.
- If you changed the app views, run `pnpm test` in `apps/desktop`.
- Keep Spanish and English text in sync.
- Use fictional data in tests, fixtures and screenshots.
- Follow [DESIGN.md](DESIGN.md) for anything visible.

## Connectors

A connector is a separate program that speaks JSON-RPC 2.0 over standard input and output, in any language. The protocol is described in section 7 of [docs/plan.md](docs/plan.md). The connector SDK and its test kit arrive in phase 4.

## Conduct

Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md).
