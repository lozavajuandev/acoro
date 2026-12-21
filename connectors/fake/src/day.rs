// SPDX-License-Identifier: GPL-3.0-or-later

//! The fictional workday of the mockup, as the events each source would send.
//!
//! Every person, company, address and message here is invented.

use acoro_protocol::{
    AgentState, ApprovalRequest, AttachmentInfo, Body, ConversationKind, ConversationUpsert, Event,
    IdentityUpsert, MessageUpsert,
};

use crate::FakeAccount;

/// Remote ids of the fictional workday, for tests and demonstrations.
pub mod ids {
    /// Channel *Diseño* in Mattermost.
    pub const DISENO: &str = "mm-c-diseno";
    /// Channel *Anuncios* in Mattermost.
    pub const ANUNCIOS: &str = "mm-c-anuncios";
    /// Mail thread *Contrato de arriendo*.
    pub const CONTRATO: &str = "mail-t-contrato";
    /// An older mail thread, archived, where the person answered.
    pub const VISITA: &str = "mail-t-visita";
    /// Mail from someone new, *Consulta sobre el taller*.
    pub const TALLER: &str = "mail-t-taller";
    /// A newsletter.
    pub const BOLETIN: &str = "mail-t-brujula";
    /// WhatsApp chat with Camila Torres.
    pub const CAMILA: &str = "wa-c-camila";
    /// WhatsApp group *Familia*.
    pub const FAMILIA: &str = "wa-g-familia";
    /// Claude Code session *Arreglar el cobro duplicado*.
    pub const COBRO: &str = "ag-s-cobro";
    /// Codex session *Paginar la lista de pedidos*.
    pub const PEDIDOS: &str = "ag-s-pedidos";
    /// Claude Code asks to run `git push origin arreglo-cobro-duplicado`.
    pub const PUSH: &str = "ag-ap-push";

    /// Laura Méndez, in Mattermost.
    pub const LAURA: &str = "mm-u-laura";
    /// Sofía Ramírez, in Mattermost.
    pub const SOFIA: &str = "mm-u-sofia";
    /// Andrés Ruiz, by mail.
    pub const ANDRES: &str = "andres.ruiz@correo.example";
    /// Valentina Ortiz, by mail, writing for the first time.
    pub const VALENTINA: &str = "valentina.ortiz@correo.example";
    /// The newsletter *Revista Brújula*.
    pub const BRUJULA: &str = "boletin@brujula.example";
    /// Camila Torres, in WhatsApp.
    pub const CAMILA_TORRES: &str = "wa-u-camila";
    /// Marta, in the WhatsApp group.
    pub const MARTA: &str = "wa-u-marta";
    /// The agent Claude Code.
    pub const CLAUDE: &str = "ag-a-claude";
    /// The agent Codex.
    pub const CODEX: &str = "ag-a-codex";
}

/// Name of the person who owns the fictional accounts.
pub(crate) const ME_NAME: &str = "Yo";

/// Remote id of the person in each account.
pub(crate) fn me(account: FakeAccount) -> &'static str {
    match account {
        FakeAccount::Mattermost => "mm-u-yo",
        FakeAccount::Mail => "yo@correo.example",
        FakeAccount::Whatsapp => "wa-u-yo",
        FakeAccount::Agents => "ag-u-yo",
    }
}

/// RFC 3339 text of a time in Unix milliseconds.
pub(crate) fn rfc3339(millis: i64) -> String {
    jiff::Timestamp::from_millisecond(millis)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_string()
}

const MINUTE: i64 = 60 * 1000;

pub(crate) fn person(id: &str, name: &str, address: Option<&str>, contact: bool) -> Event {
    Event::IdentityUpsert(IdentityUpsert {
        identity_id: id.into(),
        name: name.into(),
        address: address.map(Into::into),
        contact: Some(contact),
        is_me: None,
    })
}

fn myself(account: FakeAccount) -> Event {
    Event::IdentityUpsert(IdentityUpsert {
        identity_id: me(account).into(),
        name: ME_NAME.into(),
        address: None,
        contact: None,
        is_me: Some(true),
    })
}

/// A conversation with nothing but its id, kind and title.
pub(crate) fn conversation(id: &str, kind: ConversationKind, title: &str) -> ConversationUpsert {
    ConversationUpsert {
        conversation_id: id.into(),
        kind,
        title: title.into(),
        folder: None,
        counterpart: None,
        muted: None,
        following: None,
        archived: None,
        agent_state: None,
        read_up_to: None,
    }
}

/// A plain message from someone else.
pub(crate) fn message(
    conversation_id: &str,
    remote_id: &str,
    author: &str,
    author_name: &str,
    sent_at: i64,
    text: &str,
) -> MessageUpsert {
    MessageUpsert {
        conversation_id: conversation_id.into(),
        remote_id: remote_id.into(),
        author: author.into(),
        author_name: Some(author_name.into()),
        from_me: false,
        sent_at: rfc3339(sent_at),
        body: Body::plain(text),
        mentions_me: false,
        to_me: false,
        recipient_count: None,
        bulk: false,
        to: Vec::new(),
        reply_to: None,
        edited_at: None,
        client_id: None,
        attachments: Vec::new(),
    }
}

/// A mail to the person alone.
pub(crate) fn mail_to_me(mut message: MessageUpsert) -> MessageUpsert {
    message.to_me = true;
    message.recipient_count = Some(1);
    message.to = vec![me(FakeAccount::Mail).into()];
    message
}

fn mattermost(now: i64) -> Vec<Event> {
    use ids::{ANUNCIOS, DISENO, LAURA, SOFIA};
    let mut mention = message(
        DISENO,
        "mm-p-2",
        LAURA,
        "Laura Méndez",
        now - 5 * MINUTE,
        "¿Puedes revisar la propuesta antes de las 4?",
    );
    mention.mentions_me = true;
    vec![
        myself(FakeAccount::Mattermost),
        person(LAURA, "Laura Méndez", None, true),
        person(SOFIA, "Sofía Ramírez", None, true),
        Event::ConversationUpsert(conversation(DISENO, ConversationKind::Channel, "Diseño")),
        Event::ConversationUpsert(conversation(
            ANUNCIOS,
            ConversationKind::Channel,
            "Anuncios",
        )),
        Event::MessageUpsert(message(
            DISENO,
            "mm-p-1",
            LAURA,
            "Laura Méndez",
            now - 13 * MINUTE,
            "Subí la propuesta al canal, con los textos nuevos.",
        )),
        Event::MessageUpsert(mention),
        Event::MessageUpsert(message(
            ANUNCIOS,
            "mm-p-3",
            SOFIA,
            "Sofía Ramírez",
            now - 30 * MINUTE,
            "Mañana a las 7 hay mantenimiento del servidor de pruebas.",
        )),
    ]
}

fn mail(now: i64) -> Vec<Event> {
    use ids::{ANDRES, BOLETIN, BRUJULA, CONTRATO, TALLER, VALENTINA, VISITA};
    let day = 24 * 60 * MINUTE;
    let mut visit = conversation(VISITA, ConversationKind::Mail, "Visita al apartamento");
    visit.archived = Some(true);
    let mut answer = message(
        VISITA,
        "mail-m-visita-2",
        me(FakeAccount::Mail),
        ME_NAME,
        now - 8 * day + 2 * 60 * MINUTE,
        "Sí, el sábado a las 10 me sirve.",
    );
    answer.from_me = true;
    answer.to = vec![ANDRES.into()];
    let mut contract = mail_to_me(message(
        CONTRATO,
        "mail-m-contrato-1",
        ANDRES,
        "Andrés Ruiz",
        now - 22 * MINUTE,
        "Hola. Te adjunto la versión con los cambios que hablamos. Si estás de acuerdo, la firmamos el lunes.",
    ));
    contract.attachments = vec![AttachmentInfo {
        id: "mail-a-contrato-v3".into(),
        name: "contrato-v3.pdf".into(),
        mime_type: Some("application/pdf".into()),
        size: Some(248_000),
    }];
    let mut newsletter = mail_to_me(message(
        BOLETIN,
        "mail-m-brujula-1",
        BRUJULA,
        "Revista Brújula",
        now - 95 * MINUTE,
        "Cinco lecturas para el fin de año, y una receta de pan sin amasar.",
    ));
    newsletter.bulk = true;
    vec![
        myself(FakeAccount::Mail),
        person(ANDRES, "Andrés Ruiz", Some(ANDRES), false),
        person(VALENTINA, "Valentina Ortiz", Some(VALENTINA), false),
        person(BRUJULA, "Revista Brújula", Some(BRUJULA), false),
        Event::ConversationUpsert(visit),
        Event::MessageUpsert(mail_to_me(message(
            VISITA,
            "mail-m-visita-1",
            ANDRES,
            "Andrés Ruiz",
            now - 8 * day,
            "¿Te sirve el sábado a las 10 para ver el apartamento?",
        ))),
        Event::MessageUpsert(answer),
        Event::ConversationUpsert(conversation(
            CONTRATO,
            ConversationKind::Mail,
            "Contrato de arriendo",
        )),
        Event::MessageUpsert(contract),
        Event::ConversationUpsert(conversation(
            TALLER,
            ConversationKind::Mail,
            "Consulta sobre el taller",
        )),
        Event::MessageUpsert(mail_to_me(message(
            TALLER,
            "mail-m-taller-1",
            VALENTINA,
            "Valentina Ortiz",
            now - 41 * MINUTE,
            "Hola, vi tu charla y quería preguntarte si el taller de enero tiene cupos.",
        ))),
        Event::ConversationUpsert(conversation(
            BOLETIN,
            ConversationKind::Mail,
            "Lo mejor de la semana",
        )),
        Event::MessageUpsert(newsletter),
    ]
}

fn whatsapp(now: i64) -> Vec<Event> {
    use ids::{CAMILA, CAMILA_TORRES, FAMILIA, MARTA};
    let mut chat = conversation(CAMILA, ConversationKind::Direct, "Camila Torres");
    chat.counterpart = Some(CAMILA_TORRES.into());
    vec![
        myself(FakeAccount::Whatsapp),
        person(
            CAMILA_TORRES,
            "Camila Torres",
            Some("+00 000 000 001"),
            true,
        ),
        person(MARTA, "Marta", Some("+00 000 000 002"), true),
        Event::ConversationUpsert(chat),
        Event::MessageUpsert(message(
            CAMILA,
            "wa-m-1",
            CAMILA_TORRES,
            "Camila Torres",
            now - 64 * MINUTE,
            "Ya reservé la mesa.",
        )),
        Event::MessageUpsert(message(
            CAMILA,
            "wa-m-2",
            CAMILA_TORRES,
            "Camila Torres",
            now - 63 * MINUTE,
            "¿Nos vemos a las 7?",
        )),
        Event::ConversationUpsert(conversation(FAMILIA, ConversationKind::Group, "Familia")),
        Event::MessageUpsert(message(
            FAMILIA,
            "wa-m-3",
            MARTA,
            "Marta",
            now - 50 * MINUTE,
            "Les mando las fotos del domingo.",
        )),
    ]
}

fn agents(now: i64) -> Vec<Event> {
    use ids::{CLAUDE, COBRO, CODEX, PEDIDOS, PUSH};
    let mut cobro = conversation(
        COBRO,
        ConversationKind::AgentSession,
        "Arreglar el cobro duplicado",
    );
    cobro.folder = Some("~/proyectos/tienda-web".into());
    cobro.counterpart = Some(CLAUDE.into());
    cobro.agent_state = Some(AgentState::Waiting);
    let mut pedidos = conversation(
        PEDIDOS,
        ConversationKind::AgentSession,
        "Paginar la lista de pedidos",
    );
    pedidos.folder = Some("~/proyectos/api-pedidos".into());
    pedidos.counterpart = Some(CODEX.into());
    pedidos.agent_state = Some(AgentState::Waiting);
    vec![
        myself(FakeAccount::Agents),
        person(CLAUDE, "Claude Code", None, true),
        person(CODEX, "Codex", None, true),
        Event::ConversationUpsert(cobro),
        Event::MessageUpsert(message(
            COBRO,
            "ag-m-1",
            CLAUDE,
            "Claude Code",
            now - 2 * MINUTE,
            "Encontré la causa y la corregí. Las pruebas pasan. Quiero subir la rama para que la revises.",
        )),
        Event::ApprovalRequest(ApprovalRequest {
            approval_id: PUSH.into(),
            conversation_id: COBRO.into(),
            agent: "Claude Code".into(),
            command: "git push origin arreglo-cobro-duplicado".into(),
            cwd: "~/proyectos/tienda-web".into(),
            requested_at: rfc3339(now - 2 * MINUTE),
            expires_at: None,
            description: Some("Subir la rama para que la revises.".into()),
        }),
        Event::ConversationUpsert(pedidos),
        Event::MessageUpsert(message(
            PEDIDOS,
            "ag-m-2",
            CODEX,
            "Codex",
            now - 8 * MINUTE,
            "Terminé: las 14 pruebas pasan. ¿Abro el PR?",
        )),
    ]
}

/// What each source says at `now`, the moment of the mockup.
pub(crate) fn workday(account: FakeAccount, now: i64) -> Vec<Event> {
    match account {
        FakeAccount::Mattermost => mattermost(now),
        FakeAccount::Mail => mail(now),
        FakeAccount::Whatsapp => whatsapp(now),
        FakeAccount::Agents => agents(now),
    }
}

/// A message that live mode can bring.
pub(crate) struct Live {
    pub(crate) account: FakeAccount,
    pub(crate) conversation: &'static str,
    pub(crate) author: &'static str,
    pub(crate) author_name: &'static str,
    pub(crate) text: &'static str,
    pub(crate) mentions_me: bool,
}

/// What live mode brings, in turn.
pub(crate) const LIVE: &[Live] = &[
    Live {
        account: FakeAccount::Mattermost,
        conversation: ids::DISENO,
        author: ids::LAURA,
        author_name: "Laura Méndez",
        text: "Ya dejé comentarios en la propuesta.",
        mentions_me: false,
    },
    Live {
        account: FakeAccount::Whatsapp,
        conversation: ids::CAMILA,
        author: ids::CAMILA_TORRES,
        author_name: "Camila Torres",
        text: "Llego en diez minutos.",
        mentions_me: false,
    },
    Live {
        account: FakeAccount::Mattermost,
        conversation: ids::ANUNCIOS,
        author: ids::SOFIA,
        author_name: "Sofía Ramírez",
        text: "El mantenimiento terminó antes de lo previsto.",
        mentions_me: false,
    },
    Live {
        account: FakeAccount::Agents,
        conversation: ids::PEDIDOS,
        author: ids::CODEX,
        author_name: "Codex",
        text: "Abrí el PR. ¿Lo revisas cuando puedas?",
        mentions_me: false,
    },
    Live {
        account: FakeAccount::Mail,
        conversation: ids::CONTRATO,
        author: ids::ANDRES,
        author_name: "Andrés Ruiz",
        text: "Te reenvío la última página firmada.",
        mentions_me: false,
    },
    Live {
        account: FakeAccount::Whatsapp,
        conversation: ids::FAMILIA,
        author: ids::MARTA,
        author_name: "Marta",
        text: "¿Quién lleva el postre el domingo?",
        mentions_me: false,
    },
    Live {
        account: FakeAccount::Mattermost,
        conversation: ids::DISENO,
        author: ids::LAURA,
        author_name: "Laura Méndez",
        text: "¿Te parece si lo vemos mañana a primera hora?",
        mentions_me: true,
    },
];
