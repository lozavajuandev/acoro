# Acoro

[English](README.md)

Acoro es una bandeja tranquila para la barra de menú del Mac. Junta el correo, Mattermost, WhatsApp y tus agentes de IA en una sola consola, donde cada fuente es una línea y una lámpara encendida quiere decir que alguien te espera. Respondes en la misma fila, das por hecho, pospones y apruebas el comando de un agente después de leerlo completo. Cualquiera puede agregar una fuente escribiendo un conector.

**En desarrollo.** La app ya se puede probar con cuatro cuentas ficticias. Todavía no se conecta a cuentas reales. La base de prueba está cifrada y guarda su clave en un archivo local de desarrollo. El Llavero está previsto para las cuentas reales. Consulta el [plan](docs/plan.md).

[dev by Juan José](https://juanjoselozano.com) · También desarrollo [Atempo](https://github.com/lozavajuandev/atempo), una app para ver cómo usas tu tiempo en el Mac.

## Repositorio

| Ruta | Qué tiene | Licencia |
|---|---|---|
| `crates/acoro-protocol` | Tipos del protocolo de conectores y su JSON Schema | Apache-2.0 |
| `crates/acoro-store` | Base cifrada, migraciones y búsqueda | GPL-3.0-or-later |
| `crates/acoro-core` | Reglas de la bandeja, cola de salida y aprobaciones | GPL-3.0-or-later |
| `connectors/fake` | Un conector con datos ficticios, para desarrollar y probar | GPL-3.0-or-later |
| `apps/desktop` | La app de la barra de menú: Tauri con vistas en React | GPL-3.0-or-later |
| `docs` | El plan, el estudio del nombre y el boceto navegable | GPL-3.0-or-later |

El sistema de diseño está en [DESIGN.md](DESIGN.md) y el contexto del producto en [PRODUCT.md](PRODUCT.md), los dos en inglés.

## Compilar

Hace falta Rust 1.100 o más nuevo, Node.js 22.23 o más nuevo y pnpm 12. En macOS bastan las Command Line Tools de Xcode.

```sh
# Paquetes del núcleo y sus pruebas
cargo test -p acoro-protocol -p acoro-store -p acoro-core -p acoro-connector-fake

# La app, con datos ficticios
cd apps/desktop
pnpm install
pnpm tauri dev
```

## Licencia

Acoro es software libre bajo la [Licencia Pública General de GNU, versión 3 o posterior](LICENSE). El protocolo y el kit de conectores usan la [Licencia Apache 2.0](LICENSE-APACHE), así que un conector puede llevar la licencia que su autor quiera. [COPYING.APPSTORE.md](COPYING.APPSTORE.md) explica cómo se pueden distribuir las partes con GPL en las tiendas de apps.

Cada aporte lleva la firma del Developer Certificate of Origin. Ver [CONTRIBUTING.md](CONTRIBUTING.md).
