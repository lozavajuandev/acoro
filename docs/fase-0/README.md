# Fase 0 · Informe parcial

21 de diciembre de 2026. La app para Mac ya usa el núcleo de Rust y la base cifrada. Las cuatro cuentas son ficticias. Las respuestas y los permisos de la demostración se quedan en el equipo.

| Prueba | Resultado |
|---|---|
| [S1 · Panel del Mac](s1-panel.md) | Parcial. La compilación de lanzamiento abrió la bandeja y ajustó el panel a 384 × 859 puntos. Con la pantalla bloqueada no se pudieron comprobar el foco, el clic fuera, la pantalla completa, el tiempo de apertura ni la memoria en reposo de la app con WebKit. |
| S2 · WhatsApp | Pendiente de una prueba de 48 horas con un número secundario. |
| S3 · Agentes | Pendiente de validar sesiones, historial y permisos con agentes reales por ACP. |
| S4 · Accesos | Pendiente de probar Mattermost y correo con cuentas reales. |
| [S5 · Búsqueda cifrada](s5-base-cifrada.md) | Cumple. El 95 % de las búsquedas en 500.000 mensajes tardó como máximo 57 ms. Se mantiene FTS5. |

## Probar la bandeja

Sigue las [instrucciones de compilación](../../README.es.md#compilar). En la barra de menú, haz clic en las tres lámparas para abrir el panel. El clic secundario permite abrir la ventana o salir. Para simular mensajes nuevos cada 45 segundos, inicia la app con `ACORO_LIVE=1 pnpm tauri dev` desde `apps/desktop`.

La base de prueba y su clave se guardan en la carpeta de datos de la aplicación, en archivos separados. En macOS la clave se crea con permisos 0600. Antes de incorporar cuentas reales se debe integrar el Llavero.
