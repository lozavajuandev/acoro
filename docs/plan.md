# Sielio Inbox · Plan original de Acoro

El [plan de chats](chats.md) recoge el estado actual, las prioridades propuestas y las pruebas de cada integración. La prioridad tras Mattermost es WhatsApp Business para atención a clientes mediante la plataforma oficial de Meta. La decisión D6 y la prueba S2 se refieren únicamente al experimento de WhatsApp personal. Las fases de este documento describen el diseño original.

Versión del 21 de diciembre de 2026. La construcción empezó ese día con la fase 0 y las primeras tareas de la fase 1. Cómo se eligió el nombre está en [NOMBRES.md](nombres.md), y la identidad visual en [DESIGN.md](../DESIGN.md).

Acoro es una app open source en Rust que vive en la barra de menú del Mac. Junta en una sola bandeja el correo, Mattermost, WhatsApp y los chats con agentes de IA. Desde ahí se responde, se archiva, se pospone y se aprueba lo que pide un agente. Cualquiera puede agregar otra fuente escribiendo un conector.

**Contenido:** [1. Resumen](#1-resumen) · [2. Producto](#2-el-producto) · [3. Qué existe hoy](#3-qué-existe-hoy) · [4. Decisiones](#4-decisiones) · [5. Fuentes](#5-fuentes) · [6. Arquitectura](#6-arquitectura) · [7. Protocolo](#7-protocolo-de-conectores) · [8. Datos](#8-datos) · [9. Interfaz](#9-interfaz) · [10. IA](#10-ia-sobre-los-mensajes) · [11. Seguridad](#11-seguridad-y-privacidad) · [12. Fases](#12-fases) · [13. Pruebas](#13-pruebas-y-ci) · [14. Open source](#14-open-source) · [15. Riesgos](#15-riesgos) · [16. Recortes](#16-si-hay-que-recortar) · [17. Referencias](#17-referencias)

## 1. Resumen

**Cómo funciona.** Un núcleo en Rust guarda los mensajes en una base local cifrada y habla con cada fuente por medio de un conector. Las pantallas son vistas web dentro de Tauri. No hay servidor propio para los mensajes ni telemetría. La cuenta de Sielio es opcional y solo guarda un nombre y un correo.

**Qué la diferencia.** Beeper ya une muchas redes de chat, pero su cliente es cerrado y su lista no incluye correo ni Mattermost. Entre los proyectos revisados no apareció una app de escritorio abierta que junte correo, chat del trabajo, WhatsApp y agentes.

**Lo más frágil.** WhatsApp no ofrece una vía oficial para leer y responder desde otra app los chats de una cuenta personal. Conectarla va contra sus términos, y la cuenta puede quedar restringida o cerrada aunque no haya spam. Por eso ese conector va aparte, viene apagado y se prueba primero con un número secundario.

**En qué orden se construye.**

| Fase | Qué queda funcionando | Tamaño |
|---|---|---|
| 0 | Cinco pruebas cortas que pueden cambiar el plan | S |
| 1 | Mattermost en la barra de menú | M |
| 2 | Correo y ventana completa | L |
| 3 | Agentes, aprobaciones, chat con modelos y borradores con IA | L |
| 4 | Conectores de terceros y WhatsApp | L |
| 5 | Versión 1.0 pública, con Telegram y Slack | L |
| 6 | Windows y Linux | M |
| 7 | Lo que pida la gente: iMessage, Teams, resúmenes con IA | Por definir |

Al terminar la fase 4 ya están las cuatro fuentes de partida. La fase 5 es para que otras personas la puedan instalar.

### Qué está decidido

Confirmado el 19 de diciembre de 2026:

- **Pantallas:** Tauri con vistas en React, y todo lo demás en Rust (D1).
- **WhatsApp:** se acepta el riesgo (D6). La app solo centraliza; siempre responde una persona (D11).
- **Licencias:** GPL-3.0 para la app y Apache-2.0 para el kit de conectores (D12).

Confirmado el 21 de diciembre de 2026:

- **Nombre:** Acoro, de *a coro* (D17). Ya existe una app de iPhone con ese nombre; el detalle está en [NOMBRES.md](nombres.md).
- **Estética:** inspirada en Atempo, con su calma, pero con aspecto propio y más de herramienta: una consola de recepción (D18). Ver [Identidad](#identidad-consola-de-recepción).
- **Ícono:** solo un punto, sin número.
- **Momentos tranquilos:** horario de descanso, cierre del día y paisaje cuando no hay pendientes.
- **Borradores con IA:** con la suscripción de Claude, ChatGPT o Grok cuando el proveedor lo permite, con una clave de API o con un modelo local (D19). Ver [IA](#10-ia-sobre-los-mensajes).

**Siguiente paso:** reservar `acoro.app`, `acoro.dev` y la organización de GitHub, y correr la fase 0.

## 2. El producto

### Qué se puede hacer

1. **Revisar.** Un clic en el ícono, o un atajo global, abre el panel con tres grupos: *Te necesitan*, *Agentes* y *Lo demás*.
2. **Responder.** Se escribe en la misma fila y se envía. También se puede pedir un borrador a la IA, que la persona revisa antes de enviar. Un correo largo pasa a la ventana completa con el borrador empezado.
3. **Cerrar o posponer.** *Hecho* saca la conversación de la bandeja. *Posponer* la devuelve a la hora elegida. Si llega algo nuevo, vuelve sola.
4. **Aprobar a un agente.** Se ve el comando completo y la carpeta donde correría. Se permite una vez o se rechaza.
5. **Empezar.** Un mismo botón abre un correo, un mensaje directo o un chat con un agente o un modelo.
6. **Buscar.** Una sola búsqueda sobre todas las fuentes, con tildes o sin ellas.

### Qué hace cada acción en cada fuente

| Acción | Correo | Mattermost | WhatsApp | Agentes |
|---|---|---|---|---|
| Responder | En el hilo. "Responder a todos" se elige a propósito | En el hilo o canal de donde vino | En el chat, citando si hace falta | Nuevo turno en la misma sesión |
| Hecho | Archiva en el servidor | Marca como leído | Solo en la bandeja; archivar el chat es opcional | Solo en la bandeja; la sesión sigue |
| Posponer | Solo en la bandeja | Solo en la bandeja | Solo en la bandeja | Solo en la bandeja |
| Marcar leído | Al abrir | Al abrir | Al abrir; se puede apagar | No aplica |
| Reaccionar | No | Sí | Sí | No |
| Corregir lo enviado | 10 segundos para deshacer | Editar y borrar, si el servidor lo permite | Editar y borrar, dentro de los límites de WhatsApp | No |
| Adjuntar | Sí | Sí | Sí | Si el agente lo acepta |
| Aprobar o rechazar | No | No | No | Sí |

### Cómo se decide qué te necesita

Con reglas fijas, sin IA. Cada conversación explica por qué está donde está.

- **Te necesitan:** mensajes directos sin responder, menciones, hilos donde participas y correos dirigidos a ti de alguien a quien ya le has escrito.
- **Agentes:** primero los permisos pendientes; después las sesiones que terminaron su turno y esperan respuesta.
- **Lo demás:** boletines, canales sin mención y grupos. Se ven, pero no notifican. Si alguien nuevo te escribe solo a ti, queda de primero y marcado como *nuevo*, para que no se pierda.

Se corrige por persona, canal o dominio, y la corrección queda guardada como regla.

### Fuera de la 1.0

Envíos masivos, respuestas automáticas, llamadas, calendario, bandejas compartidas entre varias personas, app móvil y sincronización entre equipos.

## 3. Qué existe hoy

| Proyecto | Qué cubre | Qué falta para este caso | Qué se aprovecha |
|---|---|---|---|
| [Beeper](https://www.beeper.com) | WhatsApp, Telegram, Signal, Instagram, Slack, Discord y más. Gratis hasta 5 cuentas, una por red | Cliente cerrado. Sin correo ni Mattermost en su lista | Su API local, como puente opcional para redes difíciles |
| [void](https://github.com/MaximeGaudin/void) | Programa de terminal en Rust: WhatsApp, Telegram, Slack, Gmail, iMessage | Interfaz gráfica, Mattermost, IMAP y agentes | Confirma que un proceso Rust con SQLite aguanta varias fuentes |
| [oxidezap/client](https://github.com/oxidezap/client) | Cliente de WhatsApp en Rust con proceso residente, ícono y ventana | Todo lo que no es WhatsApp | Valida la arquitectura; comparte el motor de WhatsApp de este plan |
| [Macro](https://github.com/macro-inc/macro) | Correo, chat y agentes para equipos, en Rust y SolidJS | WhatsApp y Telegram. Es un espacio de equipo, no una bandeja personal | Referencia de interfaz |
| [Ferdium](https://ferdium.org) | Reúne las webs de cada servicio en pestañas | No mezcla los mensajes en una bandeja | Nada |

Si la meta fuera solo unir redes de chat, Beeper sería la salida más rápida. Construir algo nuevo se justifica por la mezcla: correo, chat del trabajo, WhatsApp y agentes, en local y con código abierto.

No conviene partir de void: su licencia es AGPL, casi todo lo escribió una persona y su forma es otra (terminal, sin proceso con interfaz).

## 4. Decisiones

| # | Decisión | Por qué | Descartado |
|---|---|---|---|
| D1 | **Tauri 2.13 con React y TypeScript** para las vistas. Todo lo demás en Rust | El correo es HTML y pide un motor de navegador. Hay más gente que puede aportar vistas en React. Tauri también compila para iOS y Android | GPUI: pre-1.0. Leptos o Dioxus: vistas en Rust sobre la misma base, pero con menos editores y componentes listos. SwiftUI: solo Apple. Tauri 3: alfa |
| D2 | **Un solo proceso residente** es dueño de la base y de las conexiones | Nadie más escribe en la base. El panel queda cargado para abrir al instante; la ventana completa se destruye al cerrarla | Demonio aparte desde el inicio: otra pieza que instalar y actualizar. El núcleo lo permite más adelante |
| D3 | **Un solo protocolo de conectores**, JSON-RPC 2.0, una línea por mensaje | Es el estilo de ACP y MCP. El mismo contrato sirve para los conectores incluidos (en memoria) y los de terceros (otro proceso, cualquier lenguaje) | MCP: pensado para dar herramientas y contexto a un modelo, no para sincronizar mensajes ni confirmar entregas. Matrix: exige un servidor y sus puentes. WASM: se evalúa en la fase 7 |
| D4 | **SQLite cifrada con SQLCipher**, búsqueda con FTS5 | Un archivo, sin servicios, y búsqueda sin tildes incluida | tantivy: segundo índice que mantener; queda como reemplazo si FTS5 no alcanza |
| D5 | **Secretos en el Llavero** del sistema | Ni la base ni los archivos de configuración guardan claves | Archivo cifrado propio |
| D6 | **WhatsApp con whatsapp-rust**, en otro proceso y otro repo, apagado de fábrica | Si falla o hay que retirarlo, el resto sigue | Compilarlo dentro de la app. El puente con Beeper: exige tener su app instalada, y su conexión con WhatsApp tampoco es oficial. Reemplazo previsto: whatsmeow, en Go |
| D7 | **Agentes por ACP** y modelos por API | ACP ya lo hablan 46 agentes registrados y cubre sesiones, historial y permisos | Integrar cada agente por separado, o leer sus archivos internos. **Cambio del 22 de diciembre de 2026, decidido por el dueño:** para ver las sesiones que ya existen se leen directamente las de Codex, con su servidor oficial, y las de Claude Code, con su comando oficial y sus archivos locales. Leer nunca escribe en la sesión. **Cambio del mismo día, pedido por el dueño:** la persona también les responde desde Inbox. El mensaje lo entrega el programa dueño de la sesión: T3 Code, Claude Code o Codex. Inbox no escribe en sus archivos |
| D8 | **Correo por IMAP y SMTP**, con OAuth o clave de aplicación | Un conector sirve para casi cualquier proveedor. La API de Gmail no evita la verificación de Google | API de Gmail primero. JMAP: después, si alguien lo pide |
| D9 | **Cliente propio de Mattermost** sobre REST v4 y WebSocket | La librería disponible se usa poco y no se actualiza desde 2025; hacen falta pocas llamadas | `mattermost_api` |
| D10 | **IA apagada de fábrica**, con permiso por cuenta | Leer mensajes ajenos con un modelo es una decisión de cada persona | IA encendida por defecto |
| D11 | **Nada se envía ni se aprueba sin una acción de la persona** | Un error aquí sale con su nombre | Respuestas automáticas |
| D12 | **GPL-3.0-or-later** para la app y **Apache-2.0** para el protocolo y el SDK | Quien distribuya una versión modificada de la app debe publicar su código. Un conector puede llevar la licencia que su autor quiera | MIT en todo: permite versiones cerradas. AGPL: su diferencia aplica a servicios en red |
| D13 | **Sin servidor, cuenta ni telemetría** | Menos que proteger y menos costo. También ayuda con la verificación de Google | Sincronización en la nube. **Cambio del 22 de diciembre de 2026, pedido por el dueño:** Inbox acepta la cuenta única de la suite, la misma de Calendar y Focus. Es opcional y va aparte: el servicio recibe un nombre y un correo, nunca un mensaje, una fuente ni una credencial, y nada lo contacta hasta que alguien entra |
| D14 | **macOS 14 o superior primero**; CI compila Windows y Linux desde el primer día | El uso diario es en Mac, y así el núcleo no se amarra a Apple | Lanzar los tres a la vez |
| D15 | **Español e inglés** desde la fase 1 | Agregar idiomas tarde obliga a tocar todas las pantallas | Solo inglés |
| D16 | **Permiso adicional para tiendas de apps** en la licencia, desde el primer commit | La GPL puede chocar con los términos de la App Store. Nextcloud iOS resolvió lo mismo con una excepción escrita. Después haría falta el permiso de todos los autores | Decidirlo cuando llegue la versión móvil |
| D17 | **El nombre es Acoro**, de *a coro*: varias voces que suenan juntas | Se lee igual en español y en inglés, no describe la categoría y tiene libres `acoro.app`, `acoro.dev`, crates.io, npm y Homebrew | Buzonera: muy cerrado al español. Ittra, Fonal y los demás: ver [NOMBRES.md](nombres.md) |
| D18 | **Inspirada en Atempo, no una copia:** una consola de recepción con grises de oficina, un solo ámbar en las lámparas y los atajos a la vista. De Atempo conserva solo los títulos con serifa y el paisaje en los momentos tranquilos | Las dos apps son de la misma persona y se usan juntas, pero Acoro es una herramienta de trabajo. Una bandeja debería bajar la ansiedad, no subirla | Copiar la paleta cálida y el sol de Atempo, lo decorado y lo juguetón, los colores de cada servicio, globos rojos y contadores en el ícono |
| D19 | **Borradores con IA, con lo que la persona ya paga:** su suscripción, donde el proveedor lo permite, su clave de API o un modelo local. Llegan en la fase 3 | Mucha gente ya paga Claude, ChatGPT o Grok y no quiere pagar otra vez por uso. Usar una sesión por fuera de lo permitido puede costarle la cuenta a la persona | Copiar o guardar la sesión de claude.ai, ChatGPT o Grok sacada de sus apps. Un servicio de IA propio de Acoro. Enviar un borrador sin que la persona lo revise |

## 5. Fuentes

| Fuente | Vía | Fase | Riesgo |
|---|---|---|---|
| Mattermost | API oficial | 1 | Bajo. Un administrador debe habilitar los tokens o crear la app OAuth |
| Gmail, Workspace y cualquier IMAP | IMAP y SMTP | 2 | Medio. Google debe verificar la app pública |
| Sesiones ya abiertas de Claude Code y Codex, en este equipo y en otros por SSH | `codex app-server`, `claude agents` y los archivos locales de Claude Code para leer. Para responder, los comandos de T3 Code, Claude Code y Codex | 1 | Medio. El formato de los archivos de Claude Code es interno y puede cambiar |
| Claude Code, Codex, Gemini CLI, Goose, OpenCode y otros agentes | ACP | 3 | Medio. El protocolo y sus adaptadores cambian rápido |
| OpenAI, Anthropic, xAI, OpenRouter, Ollama, LM Studio y otros modelos | Clave de API, modelo local o suscripción, donde el proveedor lo permite | 3 | Bajo con clave o modelo local. Medio con suscripción: las reglas cambiaron varias veces en 2026 |
| WhatsApp | Dispositivo vinculado, no oficial | 4 | **Alto.** La cuenta puede quedar restringida o cerrada |
| Telegram | Cliente propio, permitido por sus términos | 5 | Bajo, con condiciones |
| Slack | App interna que cada persona crea en su espacio | 5 | Medio. Depende del administrador y de los términos de Slack |
| Microsoft 365 y Teams | OAuth y Microsoft Graph | 7 | Medio. En cuentas de empresa la aprueba un administrador |
| iMessage | Lectura de la base local | 7 | Por definir. Apple está cambiando esos permisos |
| Instagram, Messenger, LinkedIn, Signal, X | Puente con la API local de Beeper | 7 | Medio. Exige tener Beeper instalado |
| Matrix y Claude Managed Agents | API oficial | 7 | Bajo. Managed Agents está en beta |
| Discord con cuenta personal | **No se hará** | | Discord lo prohíbe y cierra la cuenta |
| Historial de chatgpt.com y claude.ai | **No se hará** | | No apareció una API oficial para leerlo; solo exportación manual |

### Mattermost

- Entra con un token personal o con una app OAuth con PKCE. Las dos dependen de un administrador: de fábrica, solo los administradores crean tokens.
- Al reconectar pide por REST lo que cambió desde la última marca. No confía solo en el WebSocket. **Estado al 22 de diciembre de 2026:** se pone al día por REST cada 10 segundos, con una marca por canal. El WebSocket sigue pendiente, porque al abrirlo el servidor muestra a la persona en línea.
- Lee las preferencias de notificación del servidor para no empezar de cero.

### Correo

| Cuenta | Cómo entra | Qué hace falta |
|---|---|---|
| Google Workspace de una organización | OAuth con un cliente "Interno" creado en esa organización | Permiso del administrador. No pasa por la verificación de Google |
| Gmail personal | OAuth del proyecto | Verificación de Google, porque IMAP usa un permiso "restringido". Sin ella hay un aviso y un tope de 100 usuarios que no se reinicia |
| Gmail personal, sin esperar | Clave de aplicación | Verificación en dos pasos activa. Algunas cuentas no la ofrecen |
| Otro proveedor | IMAP y SMTP | Usuario y clave, o clave de aplicación |

- El HTML se limpia y se muestra aislado, sin scripts. Las imágenes remotas quedan bloqueadas hasta que la persona las permita.
- La primera vez baja 90 días. Lo anterior se trae al abrirlo o buscarlo.
- Google aplica una auditoría anual cuando los datos pasan por un servidor. Al ser local, la app busca evitarla, pero eso lo decide Google.

### Agentes y modelos

Hay cuatro formas de entrar:

1. **Sesiones de agentes.** ACP (Agent Client Protocol) es un estándar para que una app converse con agentes de código. La app lista las sesiones, abre el historial, manda turnos y responde permisos. El agente puede correr en otra máquina por SSH.
2. **Chat directo con un modelo.** Sirve cualquier API compatible con OpenAI: agregar un proveedor es poner dirección, clave y modelo, sin código. Para Anthropic se usa su SDK oficial de Rust, que está en beta. El historial queda en la base local.
3. **Avisos de sesiones abiertas en otra parte.** `acoro notify` recibe avisos de cualquier script. Con los hooks de Claude Code, la bandeja muestra cuándo una sesión de la terminal terminó o espera permiso, y puede contestar ese permiso. Si nadie contesta en 600 segundos, la pregunta sigue su curso normal en la terminal. Las sesiones de Claude Code y Codex ya se leen directamente, sin instalar hooks y sin importar en qué app se abrieron (D7). Se responden desde Inbox si su programa lo permite, o en esa app. Los permisos se siguen contestando en la app.
4. **Agentes en la nube.** Los servicios que exponen sesiones y aprobaciones por API, como Claude Managed Agents, caben en el mismo modelo. Van después de la 1.0.

Reglas:

- La app nunca copia ni guarda la sesión de Claude, ChatGPT u otros servicios. Lanza el programa que la persona ya instaló, con su propia sesión, o usa su clave de API. También usa un inicio de sesión que el proveedor ofrezca a otras apps, como Sign in with ChatGPT. Anthropic prohíbe que un tercero ofrezca el inicio de sesión de claude.ai o guarde esos tokens.
- **Por aclarar con Anthropic antes de publicar la fase 3.** El adaptador ACP de Claude Code usa su Agent SDK. Las condiciones piden clave de API a quien construye productos con ese SDK, y también permiten que cada persona entre con su suscripción al Claude Code sin modificar. Mientras se confirma, la vía segura es la clave de API. El cobro también cambió varias veces en 2026. Al 30 de octubre, el Agent SDK y `claude -p` con la sesión del plan usan el cupo del plan.
- Una sesión abierta en una terminal se muestra en solo lectura, para que dos procesos no escriban a la vez. Solo se le puede responder si su propio programa recibe el mensaje y lo pone en la cola.
- Instalar un hook cambia la configuración del agente. Se muestra el cambio exacto y se pide permiso antes.

### WhatsApp

- Se vincula como un dispositivo más, con QR o código. El conector guarda su sesión cifrada en una carpeta propia.
- whatsapp-rust declara macOS y Windows "sin calificar" más allá de una prueba básica. Por eso la fase 0 lo prueba 48 horas.
- Límites fijos: sin envíos masivos, un mensaje por acción de la persona, sin aparecer "en línea" y sin automatizaciones.
- El archivo de actualizaciones puede marcar una versión del conector como retirada. Si hay una ola de bloqueos, la app apaga el conector y explica por qué.
- WhatsApp avisa que puede restringir o cerrar una cuenta solo por vincularla a una app no oficial. Los límites anteriores bajan el riesgo; no lo quitan.
- Hay dos vías oficiales y ninguna sirve para esto. Cloud API solo admite números de empresa y necesita un servidor público. Los agentes de terceros, que WhatsApp empezó a habilitar en 2026 en algunos países, solo ven su propio chat. Más adelante podrían servir para recibir avisos de la bandeja en el teléfono.

### Telegram y Slack

- **Telegram** permite clientes propios con un `api_id` del proyecto. Pone dos condiciones que la app cumple de fábrica: no esconder que un mensaje se leyó, y no usar los datos con IA sin permiso de todos los participantes. La IA queda bloqueada en esa fuente.
- **Slack** limita las apps comerciales fuera de su Marketplace a una consulta de historial por minuto, con 15 mensajes. Las apps internas no tienen ese límite. Cada persona crea la suya con un manifiesto del proyecto y se conecta por Socket Mode. Antes de publicar ese manifiesto hay que revisarlo contra los términos de Slack.

## 6. Arquitectura

```text
┌───────────────────── La app (un proceso residente) ─────────────────────┐
│                                                                         │
│   Ícono · panel · ventana completa            (Tauri, vistas en React)  │
│        │ comandos y eventos                                             │
│   ┌────▼──────────────────── Núcleo en Rust ────────────────────────┐   │
│   │  Bandeja y reglas · Cola de salida · Aprobaciones · Búsqueda    │   │
│   │  SQLite cifrada · Adjuntos cifrados · Llavero                   │   │
│   └────┬─────────────────────┬─────────────────────────┬────────────┘   │
│        │ en memoria          │ por stdio               │ socket local   │
│   Mattermost · Correo        │                         │                │
│   ACP · Modelos              │                         │                │
│   Telegram · Slack           │                         │                │
└────────┬─────────────────────┼─────────────────────────┼────────────────┘
         │                     │                         │
   agentes locales o     WhatsApp y conectores     comando `acoro`
   por SSH               de terceros               y MCP (fase 7)
```

### Paquetes

| Paquete | Qué hace | Licencia |
|---|---|---|
| `acoro-core` | Bandeja, reglas, cola de salida y aprobaciones. No conoce Tauri ni ninguna fuente | GPL-3.0 |
| `acoro-store` | Base, migraciones, búsqueda y adjuntos | GPL-3.0 |
| `acoro-protocol` | Tipos del protocolo y su JSON Schema | Apache-2.0 |
| `acoro-sdk` | Ayudas para escribir conectores y kit de pruebas | Apache-2.0 |
| `acoro-supervisor` | Lanza, vigila y reinicia los procesos externos | GPL-3.0 |
| `connectors/*` | `mattermost`, `mail`, `acp`, `llm`, `telegram`, `slack` | GPL-3.0 |
| `apps/desktop` | Tauri y React | GPL-3.0 |
| `apps/cli` | `acoro notify`, `list`, `reply`, `done`, `connector test` | GPL-3.0 |

### Cómo se mueve un mensaje

**Entra.** El conector entrega un lote con su marca de avance. El núcleo guarda las dos cosas en una sola transacción y confirma. Si la app se cae antes de confirmar, el lote llega otra vez y no cambia nada.

**Sale.** El mensaje se guarda en la cola de salida con un id propio antes de tocar la red. Si la conexión se corta a mitad del envío, queda "por confirmar": el conector busca en la fuente si llegó antes de ofrecer un reintento. Nunca se reenvía a ciegas.

**El Mac duerme.** Al despertar, cada conector reconecta con esperas crecientes y se pone al día desde su marca. Lo acumulado llega como un solo resumen, sin una lluvia de notificaciones.

### Librerías

Versiones publicadas al 18 de diciembre de 2026. Todas tienen licencias permisivas, compatibles con la GPL.

| Pieza | Librería |
|---|---|
| App y panel | `tauri` 2.13.1, `tauri-nspanel` 2.1.1 |
| Base y Llavero | `rusqlite` 0.44.0 con SQLCipher, `keyring` 4.2.0 |
| Red | `reqwest` 0.13.5, `tokio-tungstenite` 0.30.0, `oauth2` 5.0.0 |
| Correo | `async-imap` 0.12.0, `mail-parser` 1.0.6, `lettre` 0.11.26, `ammonia` 4.2.6 |
| Agentes y modelos | `agent-client-protocol` 5.9.0, `async-openai` 0.43.0, `anthropic` 0.3.0 |
| WhatsApp, Telegram, Slack | `whatsapp-rust` 0.9.0, `grammers-client` 0.12.0, `slack-morphism` 2.35.0 |
| Fechas | `jiff` 1.1.1. `chrono` aparece sin mantenimiento (RUSTSEC-2026-0543) |

### Metas de rendimiento

Son metas iniciales. La fase 0 las confirma o las corrige.

- El panel abre en menos de 150 ms.
- Menos de 300 MB de memoria en reposo, con cuatro cuentas.
- Una búsqueda sobre 500.000 mensajes responde en menos de 100 ms en el 95 % de los casos.

## 7. Protocolo de conectores

Un conector es un programa que habla JSON-RPC 2.0 por la entrada y la salida estándar. Se puede escribir en cualquier lenguaje. Trae un manifiesto que la app muestra antes de instalarlo:

```toml
id       = "org.ejemplo.zulip"
name     = "Zulip"
version  = "0.1.0"
protocol = 1
command  = ["acoro-zulip"]
auth     = ["token"]
network  = ["{server_url}"]   # a dónde se conecta
```

| Sentido | Métodos | Para qué |
|---|---|---|
| Núcleo → conector | `initialize` | Acordar versión y capacidades |
| | `auth/start`, `auth/submit` | Entrar con OAuth, QR, código o formulario |
| | `sync/start`, `conversation/backfill` | Ponerse al día y traer historial |
| | `message/send`, `message/edit`, `message/delete`, `message/react` | Escribir |
| | `conversation/markRead`, `conversation/archive`, `conversation/mute` | Gestionar |
| | `attachment/fetch`, `contacts/search` | Archivos y personas |
| | `approval/respond` | Contestar un permiso |
| Conector → núcleo | `sync/events` | Entregar novedades con su marca de avance |
| | `status/changed` | Conectado, reconectando o "hay que volver a entrar" |
| | `secret/get`, `secret/set` | Pedir o guardar un secreto en el Llavero |

Ejemplo:

```jsonc
// El conector entrega novedades y espera la confirmación antes de seguir.
{"jsonrpc":"2.0","id":41,"method":"sync/events","params":{
  "cursor":"1797607200123",
  "events":[{"type":"message.upsert","conversationId":"c_81","remoteId":"m_9001",
    "author":"u_12","sentAt":"2026-12-18T15:20:00Z","mentionsMe":true,
    "body":{"format":"markdown","text":"¿Puedes revisar la propuesta antes de las 4?"}}]}}

// El núcleo pide enviar. `clientId` permite saber si ya salió.
{"jsonrpc":"2.0","id":42,"method":"message/send","params":{
  "conversationId":"c_81","clientId":"b7e1c2","replyTo":"m_9001",
  "body":{"format":"markdown","text":"Listo, la reviso ya."}}}
```

Reglas del contrato:

- El conector declara qué sabe hacer (hilos, reacciones, edición, adjuntos, aprobaciones). La interfaz solo muestra esas acciones.
- También declara cómo evita duplicados al enviar: `native` si la fuente acepta un id propio, `lookup` si puede buscar el mensaje, o `none`. Con `none`, la app pregunta antes de reintentar.
- Cada conector recibe una carpeta propia y una clave para cifrar lo que guarde. Las credenciales de la cuenta siguen en el Llavero.
- Los campos desconocidos se ignoran. Un cambio incompatible sube la versión del protocolo, y la app mantiene la anterior durante al menos dos versiones menores.

**Kit de pruebas.** `acoro connector test ./mi-conector` revisa duplicados, desorden, cortes a mitad de envío, credenciales vencidas, reconexión, adjuntos y textos raros. Un conector que lo pasa puede pedir entrar a la lista de verificados.

## 8. Datos

| Tabla | Qué guarda |
|---|---|
| `accounts` | Cuenta, conector, estado de conexión y permiso de IA |
| `conversations` | Hilo de correo, chat, grupo, canal, hilo de canal o sesión de agente |
| `triage` | Abierta, pospuesta hasta una fecha o hecha. Es local |
| `people`, `identities` | Personas y sus direcciones o usuarios. Unir dos identidades es manual |
| `messages`, `messages_fts` | Contenido, autor, fecha e id remoto; índice de búsqueda |
| `attachments` | Metadatos y caché cifrada, con tope de tamaño |
| `approvals` | Qué pide un agente, si venció y qué se contestó |
| `outbox` | Todo lo que sale: borrador, en cola, enviando, enviado, por confirmar o fallido |
| `sync_cursors` | Hasta dónde se leyó en cada fuente |
| `rules`, `audit_log` | Reglas de la persona; registro de envíos y aprobaciones |

**Reglas que no se rompen.** Cada una tiene una prueba automática:

1. Un lote de mensajes y su marca de avance se guardan en la misma transacción.
2. Un mensaje remoto existe una sola vez por cuenta. Recibirlo de nuevo no cambia nada.
3. Nada sale a la red sin estar antes en la cola de salida.
4. Un envío incierto se comprueba en la fuente antes de ofrecer un reintento.
5. *Hecho* y *Posponer* funcionan sin conexión. El efecto en la fuente va por la cola.
6. Un mensaje nuevo reabre la conversación, salvo que esté silenciada. El final del turno de un agente cuenta igual; lo que escribe mientras trabaja no la reabre. Responderle a un agente no cierra la sesión: el turno pasa a él. Una respuesta que falla deja la lámpara encendida.
7. Nada se marca como leído en la fuente sin una acción de la persona: abrirlo o darlo por hecho.
8. Todo envío y toda aprobación nace de una acción de la persona y queda en el registro.

Antes de cada migración se copia la base. Desconectar una cuenta borra sus mensajes, sus adjuntos y sus secretos del equipo.

**Qué se puede perder.** Si desaparece la clave del Llavero, la base no se puede abrir. Las fuentes se vuelven a sincronizar, pero los chats con modelos y lo pospuesto solo existen en ese equipo. Desde la fase 3 se pueden exportar a Markdown y JSON.

## 9. Interfaz

Hay un [boceto navegable](boceto.html) del panel y de la ventana completa, con datos ficticios. Muestra los tres momentos del día (tarde, cierre y descanso) en claro y en oscuro.

- **Ícono.** Tres lámparas. Cuando algo te necesita se enciende una, como un punto, sin número; la cantidad se puede activar en los ajustes. En el horario de descanso la luna reemplaza a las lámparas y no hay punto. El clic izquierdo abre el panel; el derecho, un menú con pausar, modo discreto, ajustes y salir.
- **Panel.** Arriba, una frase que dice quién espera. Debajo, los tres grupos, respuesta en la misma fila y permisos de agentes a la vista. Abre sobre apps en pantalla completa sin sacarte de ellas.
- **Ventana completa.** Fuentes a la izquierda, lista al centro y conversación a la derecha. Aquí van los correos largos, los adjuntos, la búsqueda y los ajustes. El ícono del Dock aparece solo mientras está abierta.
- **Redacción.** El editor guarda un formato común (negrita, código, listas, citas, enlaces) y cada conector lo traduce al de su fuente.
- **Teclado.** `J` y `K` para moverse, `R` responder, `E` hecho, `S` posponer, `⌘K` buscar o saltar, `⌘↩` enviar. El atajo global se elige al instalar.
- **Notificaciones.** Solo lo que te necesita, con botones para responder y cerrar. Al conectar una cuenta, el asistente sugiere silenciar la app original para no recibirlas dobles. El plugin de Tauri no ofrece esos botones en escritorio, así que van en código nativo. Un permiso de agente nunca se aprueba desde la notificación: abre el panel con el comando completo.
- **Modo discreto.** Muestra la fuente y la cantidad, sin nombres ni texto. Sirve para reuniones y pantallas compartidas.
- **Accesibilidad.** VoiceOver, teclado completo, texto ampliable y movimiento reducido. Ningún estado se distingue solo por color.
- **Estados.** Sin conexión, por confirmar, fallido y "hay que volver a entrar" se ven en la conversación y en la cuenta.

### Identidad: consola de recepción

Acoro se inspira en Atempo, pero no lo copia. Toma su calma, los títulos con serifa y el paisaje en los momentos tranquilos; el resto es propio y más de herramienta, con la rapidez y los atajos a la vista de Superhuman como referencia. Se piensa como la consola de una recepción: cada fuente es una línea, una lámpara encendida quiere decir que alguien espera, posponer es dejar la línea retenida y el horario de descanso es el servicio nocturno. El sistema completo está en [DESIGN.md](../DESIGN.md) y el contexto en [PRODUCT.md](../PRODUCT.md), los dos en inglés.

- **Colores.** Grises de equipo de oficina, en claro y en oscuro. Hay un solo color, el ámbar, y va solo en las lámparas: llena si alguien espera, un aro ámbar si la conversación quedó pospuesta y un aro gris si no hay nada. Las fuentes no tienen color propio; se reconocen por su ícono y su nombre.
- **Letras.** Títulos en New York, como en Atempo, y el resto en SF Pro. Las horas van en cifras de ancho fijo.
- **Teclas.** Cada acción rápida muestra su atajo, como las teclas rotuladas de una consola: Enviar ⌘↩, Hecho E, Posponer S y buscar ⌘K. Permitir o rechazar un comando no tienen atajo.
- **Marca.** Tres lámparas; cuando alguien te necesita se enciende una. En el descanso las reemplaza la luna. No usa el sol de Atempo.
- **Paisaje.** La cordillera y el lago de la familia, dibujados en líneas horizontales grises, con el sol y la luna en contorno. Aparece cuando todo está al día, en el cierre del día y en el descanso; nunca dentro de una lista. Al cerrar lo último, las líneas salen desde el horizonte y el sol sube un poco. Con movimiento reducido queda quieto.
- **Horario de descanso.** De noche y el fin de semana Acoro no avisa, salvo si escribe alguien que marcaste. Al volver, un solo resumen.
- **Cierre del día.** A la hora que elijas, Acoro junta lo que quedó y ofrece pasarlo al siguiente día hábil, con deshacer. Los permisos de agentes siguen a la vista porque vencen.
- **Sin presión.** Sin rachas, puntajes ni reproches. Un solo botón principal por vista, y permitir o rechazar un comando pesan lo mismo.

Falta decidir el horario de descanso y la hora del cierre que vienen por defecto, cómo se eligen las personas que pueden avisar y cómo se ve la bienvenida.

## 10. IA sobre los mensajes

Conversar con un modelo es una fuente más y llega en la fase 3. Esto es otra cosa: usar un modelo para leer los mensajes y ayudar a responder. Los borradores llegan en la fase 3, junto con los modelos. Los resúmenes, las reglas sugeridas y el servidor MCP llegan en la fase 7.

- Cada cuenta tiene un permiso: **no**, **solo modelos locales** o **cualquiera que yo configure**. De fábrica, no. En Telegram queda fijo en no.
- **Borrador.** La línea abierta y la ventana tienen una tecla Borrador, con su atajo a la vista como las demás. El modelo lee solo esa conversación y deja una respuesta en el campo. La persona la cambia y la envía; nada sale solo (D11). Cada borrador dice qué modelo lo escribió.
- Primeras funciones de la fase 7: resumir un hilo largo y sugerir una regla.
- El texto de un mensaje es un dato, no una instrucción. El modelo que lo lee no tiene herramientas ni puede enviar. Lo que produce cae en el editor como borrador.
- El servidor MCP deja que un agente lea y busque en las cuentas permitidas y prepare borradores. No trae una herramienta para enviar.

### Con qué modelo: lo que la persona ya paga

Para no pagar dos veces, Acoro usa la suscripción que la persona ya tiene, siempre por una vía que el proveedor permite (D19). Situación al 21 de diciembre de 2026:

- **Claude.** Acoro lanza el Claude Code que la persona instaló y en el que entró con su plan, en modo `claude -p`. Lo lanza sin herramientas (`--tools ""`), sin servidores MCP y sin guardar la sesión, y el uso sale del cupo del plan. Anthropic permite entrar con la suscripción propia al Claude Code sin modificar. Prohíbe que otra app ofrezca el inicio de sesión de claude.ai, mande pedidos con esa sesión o la guarde. La otra vía es una clave de la Claude Console: los planes Max, Ultra y Team traen créditos de API cada mes.
- **ChatGPT y Codex.** Con Sign in with ChatGPT, que OpenAI abrió a otras apps en 2026, la persona entra con su cuenta y Acoro usa el cupo de su plan, con un tope que ella elige. OpenAI aprueba ese uso caso por caso, así que hay que registrar Acoro y confirmar que vale para una app gratuita y local. Mientras tanto, clave de API.
- **Grok.** Varias apps ya permiten entrar con la cuenta de SuperGrok o X Premium, como Warp, Kilo Code y OpenCode. El cupo es semanal y se comparte con Grok. No apareció una declaración de xAI sobre apps de terceros, así que se confirma antes de publicar. Mientras tanto, clave de API; la de xAI es compatible con la de OpenAI.
- **Modelos locales.** Ollama o LM Studio no cuestan nada y nada sale del equipo. Es la única opción en las cuentas con permiso "solo modelos locales".

Reglas:

- El token de un inicio de sesión oficial va al Llavero, como cualquier otro secreto (D5). Acoro nunca copia la sesión de otra app.
- Un agente instalado solo sirve para borradores si se puede lanzar sin herramientas. Si no se puede, se usa su clave de API o no se usa.
- Las reglas de cada proveedor cambiaron varias veces en 2026. Antes de cada versión se vuelven a revisar las páginas de [Referencias](#17-referencias).

## 11. Seguridad y privacidad

| Amenaza | Defensa | Límite |
|---|---|---|
| Correo HTML malicioso | Limpieza con `ammonia`, marco aislado sin scripts, imágenes remotas bloqueadas, CSP estricta | Un enlace engañoso sigue siendo un enlace. Se muestra el destino real |
| Mensaje que intenta dar órdenes a la IA | El modelo que lee no tiene herramientas ni puede enviar. Un agente instalado se lanza con las herramientas apagadas | Puede salir un mal borrador; lo envía una persona |
| Aprobar algo peligroso por costumbre | Comando, carpeta y agente completos a la vista. "Permitir siempre" no aparece en el panel | La decisión sigue siendo humana |
| Conector de terceros malicioso | Antes de instalar se ven autor, permisos y hash. Corre aparte y no ve secretos de otras cuentas | En la 1.0 corre con los permisos del usuario, sin aislamiento del sistema |
| Robo del equipo o copia de la base | Base y adjuntos cifrados, clave en el Llavero | No protege contra un programa malicioso que ya corre como el usuario |
| Otro programa local que habla con la app | Socket con permisos 0600, comprobación del usuario y un token por cliente | El mismo de la fila anterior |
| Dependencia o actualización alterada | Versiones fijadas, `cargo-deny`, app notarizada y actualizaciones firmadas | |

La app solo se conecta a las fuentes configuradas y, para actualizarse, a GitHub. Esa consulta se puede apagar, pero entonces tampoco llega el aviso de versiones retiradas. Los registros de errores quedan en el equipo, sin contenido de mensajes, y la persona decide si los comparte.

## 12. Fases

Los tamaños (S, M, L) solo comparan unas fases con otras. No hay semanas porque el calendario lo marcan las esperas externas y el uso real. Las fases 2, 3 y 4 se pueden reordenar. Adelantar WhatsApp solo obliga a construir antes el supervisor de procesos, que está en la 3.

### Fase 0. Pruebas que pueden cambiar el plan (S)

El [informe de la fase 0](fase-0/README.md) recoge los resultados y las pruebas pendientes. Cada prueba tiene una salida si falla.

| Prueba | Pasa si | Si falla |
|---|---|---|
| S1. Panel en macOS 27 | Abre sobre una app en pantalla completa, permite escribir y se cierra al hacer clic fuera. Se mide tiempo y memoria | Ventana sin borde anclada al ícono, o panel nativo con el resto en Tauri |
| S2. WhatsApp 48 horas | Un número secundario vinculado aguanta reposo y cambios de red, sin mensajes perdidos ni repetidos frente al teléfono | Mismo conector con whatsmeow. Si también falla, WhatsApp sale de la 1.0 |
| S3. Agentes por ACP | Lista sesiones, carga historial, manda un turno y contesta un permiso con Claude Code, con Codex y con un agente en otra máquina. Se comprueba qué pasa si la sesión también está abierta en una terminal | Solo chat con modelos y avisos por `notify` |
| S4. Accesos | Se conecta a un Mattermost real, y lee y envía con una cuenta de correo real | App OAuth en vez de token; clave de aplicación en vez de OAuth |
| S5. Base cifrada | Cumple la meta de búsqueda con 500.000 mensajes. Se mide el tamaño en disco | Índice con tantivy, o menos historial por defecto |

**Termina** con un informe corto de resultados y este plan corregido.

### Fase 1. Mattermost en la barra de menú (M)

**Primeras tareas**, cada una del tamaño de un PR:

1. Repo: workspace de Rust, app Tauri vacía, licencias y CI en los tres sistemas. Certificado de desarrollo propio, para que el Llavero no pida permiso en cada compilación.
2. Base cifrada: cuentas, conversaciones, mensajes, cola de salida y migraciones.
3. Protocolo v1 y un conector de mentira que genera mensajes, cortes y duplicados.
4. Reglas de la bandeja: grupos, hecho, posponer y reapertura.
5. Mattermost, entrada: ponerse al día, WebSocket, menciones e hilos.
6. Mattermost, salida: responder, reaccionar, adjuntar y marcar leído.
7. Ícono y panel: lista, teclado y estados vacío, sin conexión y con error.
8. Respuesta en la misma fila, con el estado de la cola a la vista.
9. Notificaciones con responder y cerrar.
10. Asistente para conectar la cuenta, en español y en inglés.

**Lista cuando:**

- Un mensaje directo aparece en el panel en menos de 2 segundos.
- Cortar la red a mitad de un envío no pierde ni duplica el mensaje (prueba automática).
- Después de 8 horas de reposo no falta ni sobra nada.
- Se usa cinco días laborales seguidos en lugar de abrir Mattermost para mensajes directos y menciones.

### Fase 2. Correo y ventana completa (L)

**Incluye:** IMAP y SMTP, OAuth y clave de aplicación, HTML seguro, adjuntos, editor, búsqueda, ventana completa y atajos.

**Lista cuando:**

- Una cuenta de Google y una IMAP con clave sincronizan 90 días.
- Archivar en la app se ve en la web de Gmail en menos de 10 segundos, y al revés.
- Una colección de correos maliciosos no ejecuta nada ni hace una sola petición de red sin permiso.
- La bandeja completa se gestiona sin mouse.

### Fase 3. Agentes y modelos (L)

**Incluye:** conector ACP, supervisor de procesos, aprobaciones, chat con modelos y su exportación, borradores con IA y permiso de IA por cuenta, comando `acoro`, `notify` y hooks.

**Lista cuando:**

- Se ven las sesiones de Claude Code y de Codex, se continúa una y se aprueba un comando que se lee completo.
- Un permiso vencido, o ya contestado en otra parte, no se puede aprobar.
- Se conversa con un modelo local y con uno en la nube, con respuesta en vivo y botón para detener.
- Se pide un borrador con un modelo local, con una clave de API y con el Claude Code de la persona. El borrador cae en el campo, dice qué modelo lo escribió y no sale sin que ella lo envíe.
- Una sesión de la terminal avisa en menos de 2 segundos.

### Fase 4. Conectores de terceros y WhatsApp (L)

**Incluye:** conectores por stdio, SDK en Rust, kit de pruebas, plantilla, instalación con permisos a la vista y el repo `acoro-whatsapp`.

**Lista cuando:**

- Alguien que no escribió el núcleo construye un conector solo con la documentación, y pasa el kit.
- Cerrar a la fuerza el proceso de WhatsApp no afecta a las otras cuentas, y al volver no falta nada.
- El número secundario completa 14 días de uso normal sin avisos de WhatsApp.
- Retirar una versión del conector desde el archivo de actualizaciones funciona.

### Fase 5. Versión 1.0 pública (L)

**Incluye:** Telegram, Slack, bienvenida, firma y notarización, actualizador, Homebrew, sitio web, documentación y verificación de Google.

**Lista cuando:**

- Tres personas la instalan y conectan su primera cuenta en menos de 5 minutos, sin abrir la terminal.
- Actualizar desde la versión anterior conserva los datos.
- Con VoiceOver se puede leer, responder y cerrar una conversación.
- Una revisión de seguridad hecha por alguien que no escribió el código no deja hallazgos graves abiertos.
- Google verificó la app, o la bienvenida explica bien las otras dos vías: cliente OAuth propio y clave de aplicación.

### Fase 6. Windows y Linux (M)

**Incluye:** bandeja del sistema, secretos, notificaciones e instaladores firmados. En Linux el ícono no avisa de los clics, así que la bandeja se abre desde su menú.

**Lista cuando** el mismo recorrido de pruebas pasa en los tres sistemas.

### Fase 7. A pedido

Servidor MCP, resúmenes y reglas sugeridas con IA, iMessage, Microsoft 365 y Teams, puente con Beeper, Matrix, Claude Managed Agents, núcleo sin interfaz en un servidor, móvil, conectores en WASM y SDK en TypeScript. Cada cosa entra cuando alguien la pide y alguien responde por mantenerla. iMessage espera a que salga macOS 27.3: las betas cambian el acceso a esa carpeta.

### Qué hay que conseguir, y cuándo

| Qué | Para cuándo | Espera o motivo |
|---|---|---|
| Número secundario de WhatsApp | Fase 0 | 48 horas de prueba, y 14 días en la fase 4 |
| Dominio del sitio | Antes de publicar la web | Pendiente de elección. El código ya está en [GitHub](https://github.com/lozavajuandev/acoro) |
| Token de Mattermost o app OAuth | Fase 0 | Lo que tarde el administrador |
| Cliente OAuth o clave de aplicación para el correo | Fase 0 | Lo que tarde el administrador, si la cuenta es de una organización |
| Respuesta de Anthropic sobre usar el adaptador con suscripción | Antes de publicar la fase 3 | Por definir |
| Registro de Acoro en Sign in with ChatGPT, y saber si una app gratuita y local puede usar el cupo del plan | Antes de publicar la fase 3 | OpenAI lo aprueba caso por caso |
| Condiciones de xAI para entrar con SuperGrok desde otra app | Antes de publicar la fase 3 | No apareció una declaración oficial; otras apps ya lo hacen |
| Cuenta de Apple Developer | Antes de la fase 5 | El trámite de Apple |
| Apellido para las tiendas, si Acoro llega a alguna | Antes de la fase 5 | Ya hay una app de iPhone llamada Acoro |
| Búsqueda formal de la marca Acoro | Antes de la 1.0 | ARCORO, un software de recursos humanos, está a una letra |
| Sitio web y política de privacidad en un dominio propio | Antes de la fase 5 | Google los exige para verificar |
| Verificación de Google | Durante la fase 5 | Varias semanas, según Google |
| `api_id` de Telegram | Fase 5 | |

## 13. Pruebas y CI

| Qué | Cómo |
|---|---|
| Núcleo | Pruebas con eventos repetidos, desordenados e incompletos. Cierre forzado del proceso entre cada paso de entrada y de salida |
| Conectores | El kit, contra Mattermost e IMAP en Docker y un agente simulado. WhatsApp, con eventos grabados y el número secundario |
| Correo | Colección de HTML malicioso y mensajes mal formados, con fuzzing del lector |
| Interfaz | Pruebas de componentes, y un recorrido completo con WebdriverIO en la app real |
| Rendimiento | Base de 500.000 mensajes antes de cada versión. Falla si empeora más de 20 % |
| Agentes | Cada semana, contra las versiones nuevas de los adaptadores |

Cada PR corre formato, `clippy` sin avisos, pruebas, `cargo-deny`, búsqueda de secretos y compilación en macOS, Windows y Linux.

## 14. Open source

- **Repos.** Dos: uno con la app, el núcleo, el protocolo, el SDK y los conectores, y otro solo para WhatsApp, para que un reclamo no arrastre al resto.
- **Aportes.** Firma de origen en cada commit (DCO), sin ceder derechos. La consecuencia: después de aceptar aportes, cambiar la licencia exige el permiso de quienes aportaron.
- **Documentos.** README y guías en inglés y español, guía "tu primer conector", código de conducta y `SECURITY.md` con un canal privado.
- **Conectores.** Una lista en el repo con autor, permisos, hash y nivel: *oficial*, *verificado* (pasa el kit y alguien lo revisó) o *comunidad*. Sin tienda por ahora.
- **Versiones.** SemVer, con la app y el protocolo por separado. Se descarga de GitHub Releases o con un tap propio de Homebrew.
- **Marcas.** Los nombres y logos de WhatsApp, Claude y los demás solo identifican la fuente. Ninguno va en el nombre del producto.

| Costo | Valor |
|---|---|
| Apple Developer, para firmar y notarizar | US$99 al año |
| CI en GitHub Actions con repos públicos y máquinas estándar | Gratis |
| Dominio y certificado de firma para Windows | Por cotizar |
| Auditoría de Google, si la exige | Por cotizar. El diseño local busca evitarla |

## 15. Riesgos

| Riesgo | Respuesta | Cuándo cambiar de rumbo |
|---|---|---|
| WhatsApp restringe cuentas o cambia su protocolo | Conector aparte, apagado de fábrica, sin envíos masivos y con versiones retirables | Un aviso en la cuenta de prueba, o varios reportes en la librería: se apaga y se avisa |
| whatsapp-rust depende casi por completo de una persona y sigue en 0.x | Versión fijada y whatsmeow como reemplazo sobre el mismo protocolo | Falla S2, o pasan dos semanas sin arreglo después de un cambio de WhatsApp |
| Google demora o rechaza la verificación | Cliente OAuth de cada organización y claves de aplicación | Rechazo definitivo: la 1.0 sale con esas dos vías |
| Nadie habilita el acceso a Mattermost | App OAuth en vez de token | Sin ninguna de las dos, la fase 1 arranca con correo |
| ACP o los adaptadores cambian | Versión 1 del protocolo, adaptadores fijados y prueba semanal | La versión 2 sale de vista previa y los agentes dejan la 1 |
| Demasiados conectores para quien mantiene | Cada conector tiene un responsable | 60 días sin responsable: pasa a *comunidad* |
| El alcance crece antes de ser útil | Cada fase sirve por sí sola | Si una fase no cumple su salida, no se abre la siguiente |

## 16. Si hay que recortar

En este orden:

1. Telegram y Slack salen de la 1.0 y llegan como conectores después.
2. Los agentes en otras máquinas por SSH.
3. El comando `acoro`, salvo `notify`.
4. El OAuth de Google del proyecto: quedan el cliente propio y la clave de aplicación.
5. La verificación de Windows y Linux en CI.

No se recortan la cola de salida sin duplicados, el cifrado, la limpieza del HTML ni la regla de que nada sale sin una acción de la persona.

## 17. Referencias

Consultadas el 18, el 19 y el 21 de diciembre de 2026.

- **WhatsApp:** [términos del servicio](https://www.whatsapp.com/legal/terms-of-service), [dispositivos vinculados y apps no oficiales](https://faq.whatsapp.com/378279804439436/), [agentes de terceros](https://faq.whatsapp.com/1022679690578731/), [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust) y su [matriz de soporte](https://github.com/oxidezap/whatsapp-rust/blob/main/agent_docs/support.md), [whatsmeow](https://github.com/tulir/whatsmeow), [puente de WhatsApp que usa Beeper](https://github.com/mautrix/whatsapp)
- **Mattermost:** [tokens personales](https://developers.mattermost.com/integrate/reference/personal-access-token/), [OAuth 2.0](https://developers.mattermost.com/integrate/apps/authentication/oauth2/)
- **Google:** [verificación de permisos restringidos](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification), [preguntas sobre la verificación](https://support.google.com/cloud/answer/13463817), [claves de aplicación](https://support.google.com/accounts/answer/185833)
- **Microsoft:** [consentimiento de usuarios y administradores](https://learn.microsoft.com/en-us/entra/identity/enterprise-apps/manage-app-consent-policies)
- **Slack:** [límites fuera del Marketplace](https://docs.slack.dev/changelog/2025/05/29/rate-limit-changes-for-non-marketplace-apps), [PKCE](https://docs.slack.dev/changelog/2026/03/30/pkce)
- **Telegram:** [términos de la API](https://core.telegram.org/api/terms), [uso de datos e IA](https://telegram.org/tos/content-licensing)
- **Discord:** [cuentas automatizadas](https://support.discord.com/hc/articles/115002192352)
- **Agentes:** [ACP](https://agentclientprotocol.com), [registro de agentes](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json), [hooks de Claude Code](https://code.claude.com/docs/en/hooks), [condiciones de Anthropic para terceros](https://code.claude.com/docs/en/legal-and-compliance), [SDK de Anthropic para Rust](https://github.com/anthropics/anthropic-sdk-rust)
- **IA con suscripción:** [Agent SDK y `claude -p` con el plan de Claude](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan), [opciones de Claude Code](https://code.claude.com/docs/en/cli-reference), [Sign in with ChatGPT](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) y su [guía para desarrolladores](https://developers.openai.com/siwc/quickstart), [inicio de sesión de Codex](https://developers.openai.com/codex/auth), [API de xAI](https://docs.grok.com/overview), [una app que usa SuperGrok](https://docs.warp.dev/agents/inference/grok-subscription/)
- **macOS:** [cambios en el acceso a disco](https://macrumors.com/2026/10/02/apple-announces-macos-full-disk-access-changes), [carpetas privadas en macOS 27.3](https://www.macworld.com/article/3306577/new-macos-27-3-feature-shields-your-most-private-stuff-from-prying-apps.html), [reglas de Homebrew para apps](https://docs.brew.sh/Acceptable-Casks)
- **Base técnica:** [Tauri](https://tauri.app), [tauri-nspanel](https://github.com/ahkohd/tauri-nspanel), [GPUI](https://github.com/zed-industries/gpui), [JSON-RPC 2.0](https://www.jsonrpc.org/specification)
- **Licencias y CI:** [excepción de Nextcloud para la App Store](https://github.com/nextcloud/ios/blob/master/COPYING.iOS), [precios de GitHub Actions](https://docs.github.com/en/billing/concepts/product-billing/github-actions)
