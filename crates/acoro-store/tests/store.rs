// SPDX-License-Identifier: GPL-3.0-or-later

//! Encryption, transactions, the once-per-account rule and search.

use acoro_store::*;

const KEY: [u8; 32] = [0x5a; 32];

fn account(store: &mut Store) -> AccountRecord {
    store
        .write(|w| {
            w.upsert_account(&NewAccount {
                id: "correo",
                connector: "org.acoro.prueba",
                source: "mail",
                name: "Correo",
            })
        })
        .unwrap()
}

fn conversation(
    w: &Writer<'_>,
    account_key: i64,
    remote_id: &str,
    title: &str,
) -> ConversationRecord {
    w.insert_conversation(
        &NewConversation {
            account_key,
            remote_id,
            kind: "mail",
            title,
            folder: None,
            counterpart_id: None,
            muted: false,
            following: false,
            agent_state: None,
            archived: None,
            placeholder: false,
            read_up_to: None,
            state: TriageStatus::Open,
        },
        1_000,
    )
    .unwrap()
}

fn message<'a>(
    account_key: i64,
    conversation_id: i64,
    remote_id: &'a str,
    body: &'a str,
) -> NewMessage<'a> {
    NewMessage {
        account_key,
        conversation_id,
        remote_id: Some(remote_id),
        client_id: None,
        author_id: None,
        author_name: "Andrés Ruiz",
        from_me: false,
        sent_at: 2_000,
        body_format: "plain",
        body,
        mentions_me: false,
        to_me: true,
        recipient_count: Some(1),
        bulk: false,
        reply_to: None,
        edited_at: None,
    }
}

#[test]
fn the_file_is_encrypted_and_needs_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("acoro.db");
    {
        let mut store = Store::open(&path, &KEY).unwrap();
        assert_eq!(store.journal_mode().unwrap(), "wal");
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let account = account(&mut store);
        store
            .write(|w| {
                let c = conversation(w, account.key, "hilo-1", "Contrato de arriendo");
                w.upsert_message(&message(
                    account.key,
                    c.id,
                    "m-1",
                    "texto secreto del contrato",
                ))
            })
            .unwrap();
        store.checkpoint().unwrap();
    }

    let bytes = std::fs::read(&path).unwrap();
    assert!(
        !bytes.starts_with(b"SQLite format 3"),
        "the header is encrypted"
    );
    let needle = b"texto secreto";
    assert!(
        !bytes.windows(needle.len()).any(|window| window == needle),
        "message text is not in the file in clear"
    );

    let error = Store::open(&path, &[0x11; 32]).unwrap_err();
    assert!(matches!(error, StoreError::WrongKey), "{error:?}");

    let store = Store::open(&path, &KEY).unwrap();
    assert_eq!(store.reader().message_count().unwrap(), 1);
}

#[test]
fn a_failed_transaction_saves_nothing() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    let result: Result<(), StoreError> = store.write(|w| {
        let c = conversation(w, account.key, "hilo-1", "Contrato");
        w.upsert_message(&message(account.key, c.id, "m-1", "uno"))?;
        w.set_cursor(account.key, "17", 3_000)?;
        Err(StoreError::NotFound("on purpose".into()))
    });
    assert!(result.is_err());
    let reader = store.reader();
    assert_eq!(reader.message_count().unwrap(), 0);
    assert_eq!(reader.cursor(account.key).unwrap(), None);
    assert!(
        reader
            .conversation_by_remote(account.key, "hilo-1")
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_remote_message_exists_once_per_account() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    let (first, second, edited, stale) = store
        .write(|w| {
            let c = conversation(w, account.key, "hilo-1", "Contrato");
            let first = w.upsert_message(&message(account.key, c.id, "m-1", "uno"))?;
            let second = w.upsert_message(&message(account.key, c.id, "m-1", "uno"))?;
            let mut edit = message(account.key, c.id, "m-1", "uno, corregido");
            edit.edited_at = Some(5_000);
            let edited = w.upsert_message(&edit)?;
            // An older copy of the edit does not undo it.
            let mut older = message(account.key, c.id, "m-1", "uno");
            older.edited_at = Some(4_000);
            let stale = w.upsert_message(&older)?;
            Ok::<_, StoreError>((first, second, edited, stale))
        })
        .unwrap();
    assert!(matches!(first, UpsertOutcome::Inserted(_)));
    assert_eq!(second, UpsertOutcome::Unchanged(first.id()));
    assert_eq!(edited, UpsertOutcome::Edited(first.id()));
    assert_eq!(stale, UpsertOutcome::Unchanged(first.id()));
    let reader = store.reader();
    assert_eq!(reader.message_count().unwrap(), 1);
    assert_eq!(
        reader.message(first.id()).unwrap().unwrap().body,
        "uno, corregido"
    );
}

#[test]
fn the_echo_of_a_sent_message_does_not_duplicate_it() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    store
        .write(|w| {
            let c = conversation(w, account.key, "hilo-1", "Contrato");
            // Sent from the app: no remote id yet.
            let mut mine = message(account.key, c.id, "", "Listo, lo firmo el lunes.");
            mine.remote_id = None;
            mine.client_id = Some("cliente-1");
            mine.from_me = true;
            let mine = w.upsert_message(&mine)?.id();

            // The echo carries the client id: same row.
            let mut echo = message(account.key, c.id, "m-9", "Listo, lo firmo el lunes.");
            echo.client_id = Some("cliente-1");
            echo.from_me = true;
            assert_eq!(w.upsert_message(&echo)?, UpsertOutcome::Unchanged(mine));
            assert_eq!(w.message(mine)?.unwrap().remote_id.as_deref(), Some("m-9"));

            // An echo without the client id is merged when the send confirms.
            let mut other = message(account.key, c.id, "", "¿Y el anexo?");
            other.remote_id = None;
            other.client_id = Some("cliente-2");
            other.from_me = true;
            let other = w.upsert_message(&other)?.id();
            let mut bare_echo = message(account.key, c.id, "m-10", "¿Y el anexo?");
            bare_echo.from_me = true;
            w.upsert_message(&bare_echo)?;
            w.confirm_sent(other, "m-10", 2_500)?;
            Ok::<_, StoreError>(())
        })
        .unwrap();
    let reader = store.reader();
    assert_eq!(reader.message_count().unwrap(), 2);
}

#[test]
fn a_delete_that_arrives_first_keeps_the_message_away() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    let outcome = store
        .write(|w| {
            let c = conversation(w, account.key, "hilo-1", "Contrato");
            assert!(!w.delete_message(account.key, c.id, "m-1")?);
            w.upsert_message(&message(account.key, c.id, "m-1", "borrado en la fuente"))
        })
        .unwrap();
    assert!(matches!(outcome, UpsertOutcome::Unchanged(_)));
    assert!(store.reader().search("borrado", 10).unwrap().is_empty());
}

#[test]
fn search_ignores_accents_and_case_and_matches_prefixes() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    store
        .write(|w| {
            let c = conversation(w, account.key, "hilo-1", "Propuesta");
            w.upsert_message(&message(
                account.key,
                c.id,
                "m-1",
                "¿Puedes revisar la propuesta antes de las 4?",
            ))?;
            w.upsert_message(&message(
                account.key,
                c.id,
                "m-2",
                "La revisión quedó lista. Después hablamos.",
            ))?;
            w.upsert_message(&message(
                account.key,
                c.id,
                "m-3",
                "Reunión con el cliente el jueves",
            ))?;
            w.upsert_message(&message(
                account.key,
                c.id,
                "m-4",
                "Café y crème brûlée para la reunión",
            ))?;
            Ok::<_, StoreError>(())
        })
        .unwrap();
    let reader = store.reader();
    let ids = |query: &str| -> Vec<String> {
        let mut found: Vec<String> = reader
            .search(query, 20)
            .unwrap()
            .into_iter()
            .map(|row| {
                reader
                    .message(row.message_id)
                    .unwrap()
                    .unwrap()
                    .remote_id
                    .unwrap()
            })
            .collect();
        found.sort();
        found
    };
    assert_eq!(
        ids("revision"),
        ["m-2"],
        "without accent finds the accented word"
    );
    assert_eq!(ids("REVISIÓN"), ["m-2"], "case does not matter");
    assert_eq!(ids("revis"), ["m-1", "m-2"], "the last word is a prefix");
    assert_eq!(ids("reunion cliente"), ["m-3"], "every word must match");
    assert_eq!(ids("despues"), ["m-2"]);
    assert_eq!(ids("creme brulee"), ["m-4"]);
    assert_eq!(
        ids("andres"),
        ["m-1", "m-2", "m-3", "m-4"],
        "the author is searchable"
    );
    assert!(ids("contrato").is_empty());
    assert!(ids("\"OR*(").is_empty(), "operators are plain words");

    let hit = &reader.search("revision", 1).unwrap()[0];
    assert!(
        hit.snippet.contains("\u{2}revisión\u{3}"),
        "{:?}",
        hit.snippet
    );
    assert_eq!(hit.title, "Propuesta");
    assert_eq!(hit.source, "mail");
}

#[test]
fn deleted_and_edited_messages_update_the_index() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    store
        .write(|w| {
            let c = conversation(w, account.key, "hilo-1", "Pedido");
            w.upsert_message(&message(account.key, c.id, "m-1", "El camión llega mañana"))?;
            w.upsert_message(&message(account.key, c.id, "m-2", "Factura pendiente"))?;
            let mut edit = message(account.key, c.id, "m-1", "El tren llega mañana");
            edit.edited_at = Some(9_000);
            w.upsert_message(&edit)?;
            w.delete_message(account.key, c.id, "m-2")?;
            Ok::<_, StoreError>(())
        })
        .unwrap();
    let reader = store.reader();
    assert!(reader.search("camion", 10).unwrap().is_empty());
    assert_eq!(reader.search("tren", 10).unwrap().len(), 1);
    assert!(reader.search("factura", 10).unwrap().is_empty());
}

#[test]
fn deleting_an_account_removes_its_data_but_keeps_the_audit_log() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    store
        .write(|w| {
            let c = conversation(w, account.key, "hilo-1", "Contrato");
            w.upsert_message(&message(account.key, c.id, "m-1", "adiós"))?;
            w.set_cursor(account.key, "1", 1)?;
            w.audit(
                &NewAuditEntry {
                    action: "send",
                    account_id: Some("correo"),
                    ..Default::default()
                },
                1,
            )?;
            w.delete_account(account.key)
        })
        .unwrap();
    let reader = store.reader();
    assert_eq!(reader.message_count().unwrap(), 0);
    assert!(reader.search("adios", 10).unwrap().is_empty());
    assert_eq!(reader.cursor(account.key).unwrap(), None);
    assert_eq!(reader.audit_log().unwrap().len(), 1);
}

#[test]
fn snoozed_conversations_wake_up_when_their_time_comes() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    let id = store
        .write(|w| {
            let c = conversation(w, account.key, "hilo-1", "Contrato");
            w.set_triage(c.id, TriageStatus::Snoozed, Some(10_000), 2_000)?;
            assert!(w.wake_snoozed(9_999)?.is_empty());
            Ok::<_, StoreError>(c.id)
        })
        .unwrap();
    let woken = store.write(|w| w.wake_snoozed(10_000)).unwrap();
    assert_eq!(woken, [id]);
    assert_eq!(store.reader().triage(id).unwrap().state, TriageStatus::Open);
}

#[test]
fn the_done_list_keeps_what_the_person_closed() {
    let mut store = Store::open_in_memory().unwrap();
    let account = account(&mut store);
    let (mine, archived_there, arrived_done) = store
        .write(|w| {
            let mine = conversation(w, account.key, "hilo-1", "Contrato");
            let there = conversation(w, account.key, "hilo-2", "Visita");
            let old = w.insert_conversation(
                &NewConversation {
                    account_key: account.key,
                    remote_id: "hilo-3",
                    kind: "mail",
                    title: "Antiguo",
                    folder: None,
                    counterpart_id: None,
                    muted: false,
                    following: false,
                    agent_state: None,
                    archived: Some(true),
                    placeholder: false,
                    read_up_to: None,
                    state: TriageStatus::Done,
                },
                1_000,
            )?;
            // The person closes one; the source archives another.
            w.set_triage(mine.id, TriageStatus::Done, None, 5_000)?;
            w.set_triage_from_source(there.id, TriageStatus::Done, 6_000)?;
            Ok::<_, StoreError>((mine.id, there.id, old.id))
        })
        .unwrap();
    let reader = store.reader();
    assert_eq!(reader.done_since(0, 10).unwrap(), [mine]);
    assert_eq!(reader.done_since(5_001, 10).unwrap(), Vec::<i64>::new());
    for id in [archived_there, arrived_done] {
        assert_eq!(reader.triage(id).unwrap().state, TriageStatus::Done);
    }

    // Reopened by a new message and closed again by the person, it counts.
    store
        .write(|w| {
            w.set_triage_from_source(archived_there, TriageStatus::Open, 7_000)?;
            w.set_triage(archived_there, TriageStatus::Done, None, 8_000)
        })
        .unwrap();
    assert_eq!(
        store.reader().done_since(0, 10).unwrap(),
        [archived_there, mine]
    );
}
