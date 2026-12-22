<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Pruebas de ataque y defensa

`connectors/live/src/e2e.rs` levanta en el equipo un servidor que hace de Slack, Google, Microsoft, Mattermost, OpenAI, Anthropic, IMAP de Gmail y la cuenta de Sielio. Los conectores usan sus URL y su política TLS de producción, pero en las pruebas esos nombres apuntan al servidor local. Las sesiones de Claude Code y Codex salen de programas y carpetas de prueba. No se usa ninguna cuenta real ni sale tráfico del equipo. El código del laboratorio no forma parte de la app.

```sh
cargo test -p acoro-connector-live e2e
```

CI las ejecuta con el resto de las pruebas.

## Qué se ataca

| Superficie | Ataque | Defensa |
|---|---|---|
| Red | Certificado que no es de confianza, HTTP sin cifrar, redirección a otro servidor | TLS obligatorio y sin redirecciones. El token no sale hacia otro destino. |
| Red | Respuesta de 3 MB, servidor que no contesta | Límite de 2 MB por respuesta y 60 segundos por actualización. Cada cuenta espera por separado |
| Inicio de sesión | Respuesta falsificada, otro host, conexiones mudas al puerto local | Estado, PKCE S256, host y ruta exactos. Las visitas se atienden a la vez |
| Agentes | Nombre de equipo que en realidad es una opción o una orden para la terminal | Solo se aceptan letras, números y `. - _ @`, y debe empezar por letra o número. Después de `--`, SSH no lee opciones |
| Agentes | Mensaje de la persona que parece una opción o una orden | El mensaje viaja como dato, nunca como parte de una orden. Después de `--` no se leen opciones, y lo que Claude Code tomaría como orden no sale |
| Agentes | Sesión abierta en otro programa | No se escribe en ella: solo su propio programa entrega el mensaje |
| Mattermost | Copiar la marca de un mensaje de Inbox en otra publicación | La marca solo cuenta en tus publicaciones, y se toma la más antigua |
| Mattermost | Conexión cortada a mitad del envío | Se busca el mensaje en el canal antes de ofrecer otro intento |
| Agentes | Sesión con un identificador o una carpeta que intenta ejecutar otra orden al retomarla | El identificador se valida, la carpeta va entre comillas y la orden se arma en Rust |
| Contenido | Mensaje, correo o canal ilegible | Se omite ese elemento y se muestra el resto |
| Contenido | HTML con miles de etiquetas, mensaje enorme | HTML complejo convertido por una vía de coste lineal y texto limitado a 12.000 caracteres |
| Contenido | Nombre prestado, caracteres que ocultan o invierten texto, fecha futura | Marca «(bot)», limpieza en el núcleo y fecha limitada a la hora de recepción |
| Aprobaciones | Comando con caracteres invisibles | Se escriben a la vista, como `⟨U+202E⟩` |
| Ventanas | HTML o enlaces de un mensaje o de la terminal | React no interpreta HTML, CSP estricta y navegación limitada a la propia app |
| Cuenta de Sielio | Entrada repetida o cancelada, sesión cerrada en la web, servicio caído | Solo cuenta el último intento. La sesión cerrada se olvida, y sin conexión nadie pierde la suya |
| Envío | Fallo del proveedor después de enviar | Queda sin confirmar y no se repite |
| Datos | Lectura de los archivos, mezcla de cuentas | SQLCipher, credenciales en el Llavero y cada token solo en su servidor |

## Qué no cubre

- Las pantallas de consentimiento y los límites reales de cada proveedor. Requieren los registros OAuth de Sielio.
- Un programa que ya se ejecuta con tu sesión abierta.
- Los otros equipos que elijas. Inbox usa el acceso SSH que ya tienes y ejecuta allí un lector que no escribe nada. Cuando respondes, ejecuta el programa de la sesión con tu mensaje. Quien controle ese equipo puede cambiar lo que Inbox muestra de él.
- La firma con identidad estable. Con la firma local, cada compilación es una app distinta para macOS y el Llavero vuelve a pedir permiso.
