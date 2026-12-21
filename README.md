# Sielio Inbox

[Español](README.es.md)

Sielio Inbox brings email, team threads and conversations with AI agents into one inbox. The demo uses a sample console, where each source is a line and a lit lamp means someone is waiting. You reply in place, mark things done, snooze them, and approve an agent's command after reading all of it. Anyone can add a source by writing a connector.

**In development.** The desktop app stores history locally in SQLCipher and credentials in the OS keyring. Use Connections to authorize Gmail, Google Chat, Slack and Teams via OAuth or add OpenAI and Claude API keys. Message refresh is manual. The web demo uses fictional data. See the [registration and connection guide](docs/integraciones.md) and [plan](docs/plan.md) in Spanish.

[dev by Jay Jay](https://juanjoselozano.com) · I also build [Sielio Focus](https://github.com/lozavajuandev/atempo), a local time tracker for Mac.

## Repository

| Path | What it holds | License |
|---|---|---|
| `crates/acoro-protocol` | Connector protocol types and their JSON Schema | Apache-2.0 |
| `crates/acoro-store` | Encrypted database, migrations and search | GPL-3.0-or-later |
| `crates/acoro-core` | Inbox rules, outbox and approvals | GPL-3.0-or-later |
| `connectors/live` | OAuth, OS keyring and OpenAI, Claude, Slack, Gmail, Google Chat and Teams sources | GPL-3.0-or-later |
| `connectors/fake` | A connector with fictional data, for development and tests | GPL-3.0-or-later |
| `apps/desktop` | The menu bar app: Tauri with React views | GPL-3.0-or-later |
| `docs` | The plan, the naming study and the clickable mockup | GPL-3.0-or-later |

The design system is in [DESIGN.md](DESIGN.md) and the product context in [PRODUCT.md](PRODUCT.md).

## Build

You need Rust 1.100 or newer, Node.js 22.23 or newer and pnpm 12. On macOS, the Xcode Command Line Tools are enough.

```sh
# Core crates and their tests
cargo test -p acoro-protocol -p acoro-store -p acoro-core -p acoro-connector-fake -p acoro-connector-live

# Desktop app
cd apps/desktop
pnpm install
pnpm tauri dev

# For a separate demo with fictional accounts
ACORO_DEMO=1 pnpm tauri dev
```

## License

Sielio Inbox is free software under the [GNU General Public License, version 3 or later](LICENSE). The protocol and the connector SDK use the [Apache License 2.0](LICENSE-APACHE), so a connector can carry any license its author chooses. [COPYING.APPSTORE.md](COPYING.APPSTORE.md) explains how the GPL parts may be distributed through application stores.

Contributions need a sign-off under the Developer Certificate of Origin. See [CONTRIBUTING.md](CONTRIBUTING.md).
