# Sielio Inbox

[English](README.md)

Sielio Inbox reúne tu correo, los hilos de tu equipo y las conversaciones con agentes de IA en una sola bandeja. La demo usa una consola de ejemplo, donde cada fuente es una línea y una lámpara encendida quiere decir que alguien te espera. Respondes en la misma fila, das por hecho, pospones y apruebas el comando de un agente después de leerlo completo. Cualquiera puede agregar una fuente escribiendo un conector.

**En desarrollo.** La app nativa guarda el historial en SQLite cifrada con SQLCipher y las credenciales en el llavero del sistema. En Hilos de agentes puedes iniciar o retomar sesiones de Codex y Claude Code si están instalados. Cada cliente gestiona su cuenta e historial. Allí también ves las sesiones que ya tienes en Claude Code y Codex, en este equipo y en otros por SSH, y puedes responderles. Los mensajes de Mattermost también se responden desde Inbox. Conexiones admite Gmail, Google Chat, Mattermost, Slack y Teams por OAuth y ofrece chats opcionales por API. Algunos servicios requieren registrar la app. Mattermost y las sesiones de agentes se actualizan solos; las demás fuentes, al pulsar Actualizar. La cuenta de Sielio es opcional y es la misma de Calendar y Focus: guarda un nombre y un correo, nunca un mensaje. La demo web usa datos ficticios. Consulta la [guía de registro y conexiones](docs/integraciones.md) y el [plan](docs/plan.md).

[dev by Jay Jay](https://juanjoselozano.com) · También desarrollo [Sielio Focus](https://github.com/lozavajuandev/atempo), una app para ver cómo usas tu tiempo en el Mac.

## Repositorio

| Ruta | Qué tiene | Licencia |
|---|---|---|
| `crates/acoro-protocol` | Tipos del protocolo de conectores y su JSON Schema | Apache-2.0 |
| `crates/acoro-store` | Base cifrada, migraciones y búsqueda | GPL-3.0-or-later |
| `crates/acoro-core` | Reglas de la bandeja, cola de salida y aprobaciones | GPL-3.0-or-later |
| `connectors/live` | OAuth, llavero y conectores de OpenAI, Claude, Mattermost, Slack, Gmail, Google Chat y Teams, y sesiones de Claude Code y Codex | GPL-3.0-or-later |
| `connectors/fake` | Un conector con datos ficticios, para desarrollar y probar | GPL-3.0-or-later |
| `apps/desktop` | La app de la barra de menú: Tauri con vistas en React | GPL-3.0-or-later |
| `docs` | El plan, el estudio del nombre y el boceto navegable | GPL-3.0-or-later |

El sistema de diseño está en [DESIGN.md](DESIGN.md) y el contexto del producto en [PRODUCT.md](PRODUCT.md), los dos en inglés.

## Compilar

Hace falta Rust 1.100 o más nuevo, Node.js 22.23 o más nuevo y pnpm 12. En macOS bastan las Command Line Tools de Xcode.

```sh
# Paquetes del núcleo y sus pruebas
cargo test -p acoro-protocol -p acoro-store -p acoro-core -p acoro-connector-fake -p acoro-connector-live

# La app de escritorio
cd apps/desktop
pnpm install
pnpm tauri dev

# Para una demo aparte con cuentas ficticias
ACORO_DEMO=1 pnpm tauri dev
```

## Licencia

Sielio Inbox es software libre bajo la [Licencia Pública General de GNU, versión 3 o posterior](LICENSE). El protocolo y el kit de conectores usan la [Licencia Apache 2.0](LICENSE-APACHE), así que un conector puede llevar la licencia que su autor quiera. [COPYING.APPSTORE.md](COPYING.APPSTORE.md) explica cómo se pueden distribuir las partes con GPL en las tiendas de apps.

Cada aporte lleva la firma del Developer Certificate of Origin. Ver [CONTRIBUTING.md](CONTRIBUTING.md).
