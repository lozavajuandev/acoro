<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Sielio Inbox · Plan de chats

**Objetivo del próximo ciclo** — Abrir un chat de Mattermost en Inbox, entender quién escribió y en qué hilo, y responder una sola vez desde la cuenta elegida. El envío ya funciona. Falta que los mensajes nuevos lleguen solos.

## Qué funciona hoy

- Mattermost se actualiza solo cada 10 segundos y se responde desde Inbox. Google Chat y Teams tienen conectores de lectura manual. Slack permite seleccionar una conversación, pero el registro de Sielio para OAuth sigue pendiente. Gmail también es de lectura. Los límites, permisos y pasos de conexión están en la [guía de conexiones](integraciones.md).
- Codex y Claude Code también abren hilos nuevos en terminales integradas. Inbox mantiene separados esos hilos, los chats opcionales por API y los mensajes de las demás cuentas.
- Las sesiones de Claude Code y Codex de este equipo, y de los que elijas por SSH, se leen directamente y se actualizan solas. También se responden desde Inbox cuando su programa recibe el mensaje.
- El núcleo pregunta a cada conector si puede enviar. La ventana y el panel comparten ese dato. Un chat que solo admite lectura permite **Hecho** y **Posponer** dentro de Inbox.

## Prioridades

Primero completamos Mattermost. La siguiente integración será WhatsApp Business para atender a clientes. El orden de los demás servicios es provisional.

### 1. Hacer usable el día a día en Mattermost

1. **Identidad y destino. Hecho.** Consulta la identidad propia y resuelve los nombres de los autores en lotes. Diferencia directos, grupos y canales, y guarda la raíz del hilo. Los mensajes propios no encienden la lámpara. Falta mostrar cada hilo por separado.
2. **Actualización incremental. Hecho por REST.** Guarda hasta dónde leyó cada canal junto con los mensajes, y cada 10 segundos pide solo lo que cambió. Las pruebas cubren edición, eliminación, app cerrada, canales que fallan y acceso vencido. Faltan el reposo del Mac con un servidor real, elegir qué canales entran y respetar los silenciados. Los eventos en vivo con la [API de Mattermost](https://docs.mattermost.com/api) quedan para después: abrir el WebSocket muestra a la persona en línea, y hay que decidir si eso se acepta.
3. **Respuesta de texto. Hecho.** Antes de enviar muestra el canal y el hilo. Al enviar comprueba en el servidor que el mensaje al que respondes sea de ese canal, y al leerlo de nuevo reconoce el suyo, sin copias. Si falta el permiso, el texto queda en la conversación con el motivo y **Reintentar**. Si la red se corta a mitad del envío, busca el mensaje antes de ofrecer otro. Falta apagar el campo en los canales donde la cuenta no puede escribir: hoy se sabe al enviar.

**Criterio de salida.** Con un servidor de pruebas y mensajes ficticios, dos actualizaciones y un reinicio dejan una sola copia de cada mensaje. Una respuesta llega una vez al hilo elegido. Cambiar a solo lectura bloquea también los intentos pendientes. Revocar el acceso permite volver a autorizar sin perder el historial. La reautorización con la misma cuenta ya conserva el historial.

### 2. WhatsApp Business para clientes

**Objetivo del piloto** — Una persona atiende un número de empresa desde la Mac. Cuando un cliente escribe, aparece en **Te necesitan**. La persona identifica al cliente y el número de destino, responde, comprueba la entrega y puede marcar la conversación como hecha. Un mensaje nuevo vuelve a abrirla. Quedan fuera del piloto las campañas, las respuestas automáticas, los adjuntos y la asignación entre varios operadores.

#### Entregas y criterios de aceptación

1. **Probar la bandeja sin credenciales.** Simular un mensaje entrante, su duplicado y otro posterior del mismo cliente. Debe aparecer una conversación con dos mensajes. Separar las cuentas por negocio y número receptor. Identificar al cliente por el identificador que entrega Meta, aunque no se reciba un teléfono visible. Al posponer o marcar como hecho, solo cambia el estado local.
2. **Recibir en modo de lectura.** Usar un [número de prueba de Meta](https://developers.facebook.com/documentation/business-messaging/whatsapp/get-started). Validar el alta y la firma de los [webhooks](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/create-webhook-endpoint), rechazar eventos de números ajenos y confirmar la recepción solo después de guardarlos de forma duradera. Suspender la Mac, recibir mensajes y comprobar que al volver se recuperan sin duplicados.
3. **Responder con autorización.** Ofrecer texto libre durante las 24 horas siguientes al último mensaje del cliente. Calcular el plazo con la hora del mensaje, incluso si se recibe con retraso. Comprobarlo otra vez al despachar y reintentar. Al vencer, conservar el borrador, bloquear el envío y explicar que se requiere una [plantilla aprobada](https://business.whatsapp.com/policy). El selector de plantillas queda para otra entrega. Un nuevo mensaje del cliente reinicia el plazo. Una respuesta de la empresa no lo amplía.
4. **Confirmar la entrega.** Distinguir aceptación por la API, envío, entrega, lectura cuando se informe y fallo. Un evento duplicado o atrasado no hace retroceder el estado. Si hay un corte tras pulsar Enviar, mantener el resultado pendiente de confirmación y evitar el reenvío automático. Verificar que dos cuentas con el mismo cliente nunca intercambien mensajes.

#### Decisión pendiente sobre privacidad

Meta entrega [mensajes y estados](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/overview) a un receptor HTTPS accesible desde internet. Para mantener la arquitectura local de D13, la primera entrega usa eventos ficticios en la M4. No requiere servidor, cuentas reales ni cambios de DNS.

Para el piloto conectado se propone un receptor bajo control del negocio. El receptor verá el contenido al recibirlo. Guardará temporalmente los eventos cifrados para la Mac, sin registrar cuerpos ni secretos en los logs. La app los recogerá mediante una conexión saliente autenticada y confirmará cada lote después de guardarlo en SQLCipher. El receptor borrará los eventos confirmados y aplicará un plazo máximo a los pendientes. Si el equipo pasa más tiempo desconectado, deberá advertir que puede faltar historial. Antes del despliegue hay que acordar operador, alojamiento y plazo de retención, y aprobar explícitamente esta excepción a D13.

#### Número de producción

Si el negocio ya usa la app móvil de WhatsApp Business, comprobar primero si cumple los [requisitos de coexistencia de Meta](https://developers.facebook.com/documentation/business-messaging/whatsapp/embedded-signup/onboarding-business-app-users), incluida la vía de alta mediante un proveedor habilitado. No migrar ni desvincular el número durante el piloto. Para una cuenta que ya usa Cloud API, revisar quién gestiona su integración y cómo conservar el receptor actual.

### 3. Chats personales

| Fuente | Experiencia prevista | Condición para avanzar |
|---|---|---|
| Telegram | **Conectar → escanear QR → elegir chats**. Renovar el QR vencido y admitir el segundo factor. Empezar por texto en chats normales. | Obtener el [registro del proyecto](https://core.telegram.org/api/obtaining_api_id), probar el [flujo oficial por QR](https://core.telegram.org/api/qr-login) y cumplir las [condiciones de Telegram](https://core.telegram.org/api/terms). Respetar los estados de lectura, eliminar contenido efímero y mantener estos mensajes fuera de la IA. |
| WhatsApp personal | Mantener el experimento de D6 en otro proceso y repositorio, apagado de fábrica. Primero simular la vinculación y revocación con datos ficticios. | [WhatsApp advierte del riesgo de suspensión](https://faq.whatsapp.com/378279804439436/). Cualquier prueba de vinculación requiere aceptar expresamente el riesgo y un número secundario. Detenerla ante el primer aviso. Verificar 48 horas con reposo y cambios de red y después 14 días antes de reevaluar. |
### 4. Ampliar los conectores de trabajo

| Fuente | Siguiente entrega | Permiso de escritura que se evaluará |
|---|---|---|
| Google Chat | Selector de espacios y respuestas en el hilo original. Probar cuentas de trabajo con y sin aprobación del administrador. | [chat.messages.create](https://developers.google.com/workspace/chat/api/reference/rest/v1/spaces.messages/create) |
| Teams | Separar chats individuales de grupos, mostrar nombres y conservar la organización de la cuenta. Los canales de equipos quedan para otra entrega. | [ChatMessage.Send delegado](https://learn.microsoft.com/en-us/graph/api/chat-post-messages?view=graph-rest-1.0) |
| Slack | Conservar pendiente el registro [PKCE](https://docs.slack.dev/authentication/using-pkce/). Después probar selección de canal, paginación, respuestas de hilo y límites de uso. | [chat:write](https://docs.slack.dev/reference/methods/chat.postMessage/) asociado a la identidad que la persona autorice. |

Solicitar escritura solo cuando la persona decida activar respuestas. Si la deniega, conservar la lectura. Separar la identidad del proveedor, la cuenta y el espacio elegido antes de admitir varias cuentas del mismo servicio.

### 5. Otras redes

- **Matrix** — Evaluar el [protocolo cliente-servidor](https://spec.matrix.org/latest/client-server-api/) y un SDK mantenido. Probar verificación de dispositivos y recuperación de sesiones cifradas antes de ofrecer salas protegidas.
- **Signal, Instagram, Messenger, LinkedIn y X** — Explorar un puente opcional con la [API local de Beeper Desktop](https://developers.beeper.com/desktop-api/). Requiere Beeper abierto. Revisar por red los permisos y el tratamiento de datos fuera de Inbox antes de habilitarla.
- **iMessage** — Investigar primero qué accesos permite macOS. Sin leer la base de Mensajes ni solicitar permisos amplios durante esta fase.
- **Discord** — Limitar el estudio a una app autorizada en servidores concretos. [Discord prohíbe automatizar cuentas personales](https://support.discord.com/hc/en-us/articles/115002192352-Automated-User-Accounts-Self-Bots).

## Contrato mínimo de un conector

En `initialize`, la capacidad opcional `sendMessages` vale `false` si falta. Para responder, el conector implementa `message/send`, declara `sendMessages: true` para la cuenta autorizada y determina su estrategia `sendDedupe`. El núcleo publica `canReply` por cuenta y verifica el permiso al encolar, reintentar y entregar. Las restricciones por conversación son el siguiente nivel de control.

Cada incorporación se prueba con cuentas ficticias, cursores repetidos, llegada fuera de orden, red interrumpida, permisos revocados y reinicio. Las pruebas de ataque están en [seguridad.md](seguridad.md). Los secretos se guardan en el Llavero de cada Mac y el historial de Inbox en SQLCipher. El repositorio solo transporta código. No se comparte la base entre equipos.

## Desarrollo en el Mac

Desde la raíz del repositorio, abre la versión local con datos ficticios y recarga automática.

```sh
cd apps/desktop
ACORO_DEMO=1 ACORO_SHOW_PANEL=1 pnpm tauri dev
```

El panel se abre desde las lámparas de la barra de menú. La demo usa `acoro-dev.db`. Para comprobar conexiones reales y hilos de agentes, cierra la demo y ejecuta `pnpm tauri dev` desde esa misma carpeta. Esa modalidad usa `inbox.db` y el Llavero de este Mac, y puede requerir autorización de macOS. Nunca copies llaves de otra máquina al proyecto.
