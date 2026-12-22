<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Conectar fuentes a Sielio Inbox

Desde la barra de menú abre **Sielio Inbox → Abrir Inbox → Conexiones**. Elige el servicio y pulsa **Continuar**. Confirmas el acceso en el navegador del sistema y vuelves a la app. Si todavía no hay un registro OAuth configurado, sigue las instrucciones de abajo. Cada proveedor admite una cuenta. La demo web solo usa datos ficticios.

Para ver qué admite cada chat hoy y qué falta por desarrollar, consulta el [plan de chats](chats.md).

## Hilos de agentes

La página **Abrir Inbox → Hilos de agentes** tiene dos partes:

- **Tus sesiones.** Las de Claude Code y Codex, sin importar en qué app las abriste. Inbox las lee, te dice cuáles te esperan y te deja responderles.
- **Una terminal de Inbox.** Una sesión nueva o retomada del programa oficial de Codex o Claude Code, dentro de Inbox.

### Tus sesiones

Pulsa **Ver mis sesiones**. No hace falta cuenta ni contraseña: Inbox lee las sesiones de este equipo. Para ver también las de otros, escribe sus nombres de SSH separados por comas, por ejemplo `estudio, portatil`. Admite hasta cuatro. Sirven los equipos que ya abres con `ssh nombre` sin escribir contraseña.

- En la barra lateral aparece cada agente por su nombre, **Claude Code** y **Codex**. Al pulsarlo se ven sus sesiones con el proyecto de cada una y, si es de otro equipo, el nombre del equipo.
- **Trabajando** indica que el agente sigue en su turno. La lámpara se enciende cuando termina, te hace una pregunta o pide un permiso. Si habías marcado la sesión como hecha, el final del turno la reabre, salvo que esté silenciada.
- Una sesión terminada queda en la lista de su agente, pero no en la Bandeja ni en el panel. Tras siete días sin cambios deja de mostrarse.
- La primera vez solo se encienden las lámparas de lo que terminó en las dos horas anteriores y de lo que está esperando una respuesta.
- Inbox actualiza cada 20 segundos mientras la app está abierta. Si un equipo está apagado, conserva lo último que leyó de él y lo avisa.
- El botón **Abrir T3 Code**, **Abrir Claude** o **Abrir ChatGPT**, o la tecla **O**, abre la app donde la sesión está corriendo. Abre la app, no la sesión exacta.
- **Retomar aquí** aparece si la sesión empezó en una terminal y ya no está abierta. La continúa en una terminal de Inbox. Así dos programas no escriben a la vez en la misma sesión.
- **Hecho** y **Posponer** solo cambian Inbox. **Desconectar** borra la copia local y deja intactas las sesiones.

#### Responder a un agente

Escribe en la sesión y pulsa **Enviar** o ⌘↩. Es un turno más de esa misma sesión, en su misma carpeta. La lámpara se apaga y vuelve cuando el agente termina. Quién entrega el mensaje depende de dónde corre la sesión:

| Sesión | Quién lo entrega | Qué conviene saber |
|---|---|---|
| En T3 Code | `t3 thread send`, sin iniciar sesión | T3 Code le avisa al agente que el mensaje llegó por una herramienta. Ante algo delicado, el agente puede pedirte que lo confirmes en T3 Code. Si está trabajando, queda en la cola |
| De Claude Code, empezada en una terminal y ya cerrada | `claude --resume … --bg` | Sigue en segundo plano. **Retomar aquí** la abre en una terminal de Inbox |
| De Claude Code, abierta en otra terminal | Nadie: se responde allí | Si escribieran dos programas a la vez, Claude Code haría una copia de la sesión |
| De Codex, empezada en una terminal | `codex queue`, con el servicio de Codex | Inbox enciende ese servicio si estaba apagado, y queda encendido. Si la sesión está abierta con `--no-daemon`, el mensaje entra al cerrarla |
| De las apps de Claude y ChatGPT | Nadie: se responde allí | No ofrecen una forma de recibir mensajes de otra app |

- Los permisos y las opciones que pide un agente se contestan en su app o en su terminal.
- Claude Code toma como orden lo que empieza con `/` o `!`. Inbox no lo envía y te lo dice.
- Si el equipo está apagado o el programa no recibe el mensaje, Inbox dice por qué y no lo intenta solo: decides tú con **Reintentar**.
- Si no se sabe si llegó, lo dice. Cuando la sesión muestra el mensaje, queda como enviado.

Codex entrega sus sesiones con su servidor oficial (`codex app-server`). Claude Code dice cuáles están abiertas y en qué estado con `claude agents --json`, pero no ofrece el texto. Ese texto se lee de sus archivos en `~/.claude/projects`, cuyo formato puede cambiar con una versión nueva. Si eso pasa, hay que ajustar el lector. Inbox guarda lo que escribiste y lo que respondió el agente, sin los resultados de las herramientas ni su razonamiento. No muestra subagentes ni sesiones lanzadas por scripts.

### En una terminal de Inbox

En **Abrir Inbox → Hilos de agentes**, elige **Nuevo hilo** o **Retomar** junto a Codex o Claude Code. Puedes mantener hasta ocho pestañas abiertas. Al cerrar la ventana con sesiones activas, Inbox la oculta. Al salir de la aplicación se detienen los clientes. Guarda tu trabajo antes de salir.

- Instala los clientes oficiales por separado. En macOS se buscan `codex` y `claude` en `~/.local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin`, `/usr/local/bin` y `/usr/bin`. El botón disponible indica que se encontró el ejecutable. Comprueba la cuenta y el plan en el propio cliente.
- Para usar tu suscripción, inicia sesión con [ChatGPT en Codex](https://developers.openai.com/codex/auth) o con [Claude en Claude Code](https://code.claude.com/docs/en/authentication). Cada cliente gestiona su inicio de sesión, los permisos, el uso del plan y su historial. **Retomar** abre el selector del cliente. Para Claude Code vuelve a seleccionar la carpeta del proyecto. No se importan las conversaciones de las páginas web.
- La carpeta predeterminada es `~/Sielio`. En macOS puedes activar **Elegir carpeta de proyecto al abrir un hilo**. El directorio de trabajo no limita por sí mismo el acceso del agente. Revisa las solicitudes de permisos del cliente antes de aceptarlas.
- Inbox no adjunta mensajes de la bandeja al hilo ni copia las credenciales de los agentes. Cada cliente puede enviar al proveedor lo que escribas y el contexto del proyecto según sus propios ajustes. Su historial queda fuera de la base cifrada de Inbox.

## Qué se guarda y qué sale del equipo

- El historial de las fuentes conectadas, la búsqueda y la clasificación quedan en una base SQLite cifrada con SQLCipher en el directorio local de la app. En macOS es `~/Library/Application Support/app.acoro/inbox.db`. El archivo de desarrollo `acoro-dev.db` está separado y solo contiene datos ficticios.
- La llave aleatoria de 32 bytes y los secretos de cada conexión se guardan por separado en el llavero del sistema bajo `com.sielio.inbox.local.v1`. Si pierdes la llave, no podrás recuperar la base. Inbox se niega a reemplazarla al detectar una base sin llave. Si la app no abre, desbloquea el llavero y comprueba que no se esté ejecutando otra instancia.
- No hay servidor de Sielio para los mensajes ni para conectar las fuentes. La autorización y renovación de credenciales usan los servidores oficiales. Al conectar y al pulsar **Actualizar**, el equipo consulta al proveedor elegido. Dos fuentes se leen solas mientras la app está abierta y desde que se abre: Mattermost, cada 10 segundos en tu servidor, y las sesiones de agentes, cada 20 segundos en este equipo y, por SSH, en los que elegiste. Las demás esperan a que pulses **Actualizar**.
- Los chats opcionales por API solo envían al proveedor elegido lo que escribes en ese chat y hasta ocho intercambios anteriores del mismo chat. Tu correo y tus otros chats quedan fuera de ese contexto. El uso de API puede generar cargos. La retención del proveedor depende de sus propias condiciones.
- **Desconectar** borra de la bandeja local la cuenta y sus mensajes y elimina su credencial del llavero. El registro de auditoría permanece. No elimina los originales ni las copias de seguridad existentes. Para invalidar un permiso también en el proveedor, revócalo desde su página de seguridad. Si una autorización vence en Mattermost, Slack o Gmail, pulsa **Volver a autorizar** y entra con la misma cuenta para conservar el historial. Inbox rechaza una cuenta distinta. En Google Chat y Teams todavía hay que desconectar y volver a conectar, y eso elimina el historial local.
- La **cuenta de Sielio** es opcional y es la misma de Calendar y Focus. Se entra desde el pie de la columna izquierda y se termina en el navegador. Sielio recibe un nombre y un correo, nunca los mensajes, las fuentes ni sus credenciales. La sesión se guarda en el llavero y el nombre y el correo en `sielio.json`, en el directorio de la app. Inbox consulta `sielio-account.sielio.workers.dev` al entrar, al abrir la ventana de la cuenta y al salir. Los mensajes no dependen de ella.
- Cifrar la base protege una copia del archivo. No protege frente a un programa con acceso a tu sesión desbloqueada. La configuración de copias y sincronización del sistema operativo es independiente de Inbox.

## Registro OAuth para quien distribuye la app

Solo hacen falta registros de aplicaciones de escritorio. El flujo abre un puerto temporal en la interfaz local, usa PKCE S256 y valida el estado y la ruta de la respuesta. El puerto se cierra al recibir la respuesta, cancelar o transcurrir tres minutos. No se publican rutas OAuth en Hostinger.

Se pueden introducir los ID públicos en **Conexiones** o compilar la app con las variables de entorno `SIELIO_GOOGLE_CLIENT_ID`, `SIELIO_MICROSOFT_CLIENT_ID` y `SIELIO_SLACK_CLIENT_ID` definidas al ejecutar `pnpm tauri build`. No pongas tokens ni secretos en estas variables, el repositorio o la web. Una organización puede exigir autorización administrativa y cada proveedor tiene requisitos propios para publicar.

### Google Chat y Gmail

1. En [Google Cloud](https://console.cloud.google.com/auth/clients) configura la audiencia y los usuarios de prueba del proyecto. Habilita Google Chat API y configura la aplicación de Chat. Para Gmail habilita Gmail API, que se usa para consultar la dirección de la cuenta.
2. Crea un cliente OAuth de tipo **Aplicación de escritorio** según la [guía de Google](https://developers.google.com/identity/protocols/oauth2/native-app). Descarga su JSON y elige **Importar JSON de Google Cloud** en Inbox, o introduce el ID y, si se requiere, el secreto de ese cliente de escritorio. No uses un cliente web. El archivo original sigue en tu carpeta de descargas.
3. Autoriza cada fuente por separado. Si una de las dos ya está conectada por OAuth, Inbox reutiliza la configuración del cliente al conectar la otra. Cada permiso y renovación se gestiona por separado.

**Google Chat** consulta hasta ocho [espacios](https://developers.google.com/workspace/chat/api/reference/rest/v1/spaces/list) y hasta 15 [mensajes](https://developers.google.com/workspace/chat/api/reference/rest/v1/spaces.messages/list) de texto por espacio. Solicita `chat.spaces.readonly` y `chat.messages.readonly`.

**Gmail** usa [XOAUTH2 por IMAP](https://developers.google.com/workspace/gmail/imap/xoauth2-protocol) y requiere el permiso completo `https://mail.google.com/`. Este permiso es más amplio que las operaciones de lectura que hace Inbox. Consulta los últimos 15 correos sin marcarlos leídos, con un máximo de 64 KiB por correo y 6.000 caracteres de texto plano. Si el mensaje solo contiene HTML, muestra el asunto. También admite una [contraseña de aplicación](https://support.google.com/accounts/answer/185833) cuando la cuenta lo permite.

### Microsoft Teams

En [Microsoft Entra](https://entra.microsoft.com/) registra una aplicación para cuentas de trabajo o educativas. Si quieres ofrecerla a varias organizaciones usa la opción multiinquilino. Agrega la plataforma **Aplicaciones móviles y de escritorio**, con redirección `http://localhost` y el [flujo de código con PKCE](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow). Habilita el permiso delegado de Microsoft Graph `Chat.Read`. Inbox también pide `offline_access` para renovar el acceso. Copia el ID de aplicación en Conexiones. No se necesita secreto de servidor.

Lee hasta ocho [chats](https://learn.microsoft.com/en-us/graph/api/chat-list?view=graph-rest-1.0) y 15 [mensajes](https://learn.microsoft.com/en-us/graph/api/chat-list-messages?view=graph-rest-1.0) por chat. El contenido HTML se convierte a texto. Esta versión no incluye canales de equipos ni cuentas personales.

### Mattermost

En **Conexiones → Mattermost** indica la URL HTTPS de tu servidor y pulsa **Continuar con Mattermost**. Inbox intenta registrar un cliente público con PKCE y abre el navegador para solicitar acceso. Comprueba que el servidor y los permisos sean los esperados.

Si el administrador deshabilitó el registro dinámico, en **Opciones avanzadas** indica el ID de una [aplicación OAuth pública de Mattermost](https://developers.mattermost.com/integrate/apps/authentication/oauth2/) con redirección `http://127.0.0.1:49372/callback`. También es posible usar un token personal si el servidor lo permite. Esta integración no renueva automáticamente la sesión de Mattermost.

Al conectar, Inbox lee hasta 15 publicaciones en cada uno de los ocho canales con actividad más reciente. Después trae solo lo nuevo de todos tus canales, cada 10 segundos:

- **Nada nuevo.** Hace una sola consulta, la lista de tus canales.
- **La app estuvo cerrada o sin red.** Recuerda hasta dónde leyó cada canal y al abrir sigue desde ahí. Si en un canal cambiaron más de mil publicaciones, trae las últimas 60. Cuando muchos canales cambian a la vez, lee 16 por vuelta.
- **Ediciones y eliminaciones.** Llegan con el siguiente mensaje de ese canal. **Actualizar** vuelve a leer los ocho canales más recientes, con sus ediciones.
- **El servidor no responde.** Espera cada vez más, hasta un minuto entre intentos. Un canal que falla no detiene a los demás.

De una publicación con archivos muestra los nombres, sin descargarlos. De los avisos de una integración muestra el texto de sus tarjetas. Omite los mensajes de sistema. Muestra el nombre de cada autor, separa directos, grupos y canales, y distingue tus propios mensajes. Un directo sin responder o una mención posterior a tu último mensaje aparece en **Te necesitan**. Los nombres que elige una integración llevan la marca «(bot)».

Para responder, escribe en la conversación y pulsa **Enviar** o ⌘↩. Sale con tu nombre.

- **Mensaje directo o grupo.** Se publica en el chat. Si el último mensaje era parte de un hilo, va a ese hilo.
- **Canal.** Se publica en el hilo del último mensaje de otra persona. Inbox lo dice debajo del campo antes de enviar.
- **Si algo falla.** Sin conexión, el mensaje espera en la cola. Si el servidor lo rechaza, dice por qué y te deja reintentar. Si la conexión se corta a mitad del envío, Inbox busca el mensaje en el canal antes de ofrecer otro intento, así no sale dos veces.

Inbox no marca nada como leído en Mattermost, y leer no te muestra en línea. Por eso todavía no usa el WebSocket: al abrirlo, el servidor pone a la persona en línea. Cada publicación que envías lleva en sus propiedades un número al azar que sirve para reconocerla.

### Slack

Para preparar la distribución, crea una app en [Slack Apps](https://api.slack.com/apps). Activa [PKCE](https://docs.slack.dev/authentication/using-pkce/) en **OAuth & Permissions**. Slack trata esta opción como un cambio permanente. Registra `http://localhost:49371/callback`. Configura los permisos de usuario `channels:read`, `groups:read`, `channels:history` y `groups:history` para el selector. Incluye el ID público al compilar o introdúcelo en **Opciones avanzadas**.

Pulsa **Continuar con Slack** y elige un canal después de autorizar. Inbox ofrece hasta 200 [canales del usuario](https://docs.slack.dev/reference/methods/users.conversations/). También puedes pegar el enlace o el ID de una conversación en las opciones avanzadas. Para ID con C se piden `channels:history` y `groups:history`, con D se pide `im:history` y con G se piden `groups:history` y `mpim:history`. También se admite un token manual.

Solicita los últimos 15 mensajes de una [conversación](https://docs.slack.dev/reference/methods/conversations.history/). Reconoce tus mensajes y las menciones a tu cuenta. Los demás autores aparecen con su identificador, porque leer sus nombres exige otro permiso. No expande respuestas de hilos. En todas las fuentes de comunicación la clasificación es local. Salvo en Mattermost, la actualización es manual y las eliminaciones remotas no se sincronizan.

## Chats opcionales por API

En **Conexiones → Mostrar opciones de API** usa el ID de un modelo de texto y la [clave de OpenAI](https://platform.openai.com/api-keys) o la [clave de Anthropic](https://console.anthropic.com/settings/keys). Estos chats se facturan por separado. Se crean en Inbox y no importan el historial web. La conexión consulta los metadatos del modelo. La generación comienza al pulsar **Enviar**. OpenAI usa [Responses](https://platform.openai.com/docs/api-reference/responses/create) con `store: false` y Claude usa [Messages](https://docs.anthropic.com/en/api/messages).
