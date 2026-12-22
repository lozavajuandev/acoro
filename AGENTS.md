# Working on Acoro

- Read [docs/plan.md](docs/plan.md) before changing behavior. Its decisions (D1 to D19) and the eight rules in section 8 are binding. Each rule has an automated test.
- [DESIGN.md](DESIGN.md) is the design system for the app and the website. Amber appears only on lamps, and every quick action shows its key.
- Nothing is sent, marked read at the source or approved without an action of the person (D11). Keep it that way in code and in tests.
- Use fictional data only. Never put real names, companies, addresses, tokens or messages in code, tests, fixtures, screenshots or docs.
- No telemetry, analytics, external fonts or calls to services other than the configured sources and, only for whoever signs in, the Sielio account (D13).
- User-facing text exists in Spanish and English. Keep both in sync.
- Code, comments and commit messages are in English. Plans and notes for the owner are in Spanish.
- Start every source file with its SPDX license line. `acoro-protocol` and the SDK are Apache-2.0; everything else is GPL-3.0-or-later.
- Before delivering, run `cargo fmt`, `cargo clippy` with `-D warnings` and the tests of every crate you touched, plus `pnpm test` in `apps/desktop` when you change them.
- Do not commit, push, publish, deploy, reserve names or buy anything without the owner's explicit authorization.
