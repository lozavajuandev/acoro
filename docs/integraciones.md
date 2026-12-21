<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Conectar fuentes a Sielio Inbox

Desde la barra de menú abre **Sielio Inbox → Abrir Inbox → Conexiones**. Elige el servicio y pulsa **Continuar**. Confirmas el acceso en el navegador del sistema y vuelves a la app. Si todavía no hay un registro OAuth configurado, sigue las instrucciones de abajo. Cada proveedor admite una cuenta. La demo web solo usa datos ficticios.

## Qué se guarda y qué sale del equipo

- El historial, la búsqueda y la clasificación quedan en una base SQLite cifrada con SQLCipher en el directorio local de la app. En macOS es `~/Library/Application Support/app.acoro/inbox.db`. El archivo de desarrollo `acoro-dev.db` está separado y solo contiene datos ficticios.
- La llave aleatoria de 32 bytes y los secretos de cada conexión se guardan por separado en el llavero del sistema bajo `com.sielio.inbox.local.v1`. Si pierdes la llave, no podrás recuperar la base. Inbox se niega a reemplazarla al detectar una base sin llave. Si la app no abre, desbloquea el llavero y comprueba que no se esté ejecutando otra instancia.
- No hay servidor de Sielio para los mensajes o el inicio de sesión. La autorización y renovación de credenciales usan los servidores oficiales. Al conectar y al pulsar **Actualizar**, el equipo consulta al proveedor elegido. Al reabrir, Inbox lee el historial local sin hacer una sincronización automática.
- Los chats de IA solo envían al proveedor elegido lo que escribes en ese chat y hasta ocho intercambios anteriores del mismo chat. Tu correo y tus otros chats quedan fuera de ese contexto. El uso de API puede generar cargos. La retención del proveedor depende de sus propias condiciones.
- **Desconectar** borra de la bandeja local la cuenta y sus mensajes y elimina su credencial del llavero. El registro de auditoría permanece. No elimina los originales ni las copias de seguridad existentes. Para invalidar un permiso también en el proveedor, revócalo desde su página de seguridad. Si una autorización vence y no se puede renovar, desconecta y vuelve a conectar la fuente, teniendo en cuenta que se eliminará su historial local.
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

### Slack

En [Slack Apps](https://api.slack.com/apps) crea una app para escritorio. Activa [PKCE](https://docs.slack.dev/authentication/using-pkce/) en **OAuth & Permissions**. Slack trata esta opción como un cambio permanente. Registra `http://localhost:49371/callback`. Usa permisos de usuario según la conversación elegida. Para ID con C se piden `channels:history` y `groups:history`, con D se pide `im:history` y con G se piden `groups:history` y `mpim:history`. En Inbox usa el ID de cliente y el ID de conversación. También se puede conectar un token manual.

Solicita los últimos 15 mensajes de una [conversación](https://docs.slack.dev/reference/methods/conversations.history/). No expande respuestas de hilos. Para las cuatro fuentes de comunicación la actualización es manual, la clasificación es local y las eliminaciones remotas no se sincronizan.

## OpenAI y Claude

En Conexiones usa el ID de un modelo de texto y la [clave de OpenAI](https://platform.openai.com/api-keys) o la [clave de Anthropic](https://console.anthropic.com/settings/keys). Los chats se crean en Inbox y no importan el historial web. La conexión consulta los metadatos del modelo. La generación comienza al pulsar **Enviar**. OpenAI usa [Responses](https://platform.openai.com/docs/api-reference/responses/create) con `store: false` y Claude usa [Messages](https://docs.anthropic.com/en/api/messages).
