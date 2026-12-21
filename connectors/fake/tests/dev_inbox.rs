// SPDX-License-Identifier: GPL-3.0-or-later

//! The development inbox fills with the fictional workday, and opening it
//! again repeats nothing.

use std::time::Duration;

use acoro_connector_fake::dev_inbox;
use acoro_core::{Inbox, Snapshot};

const KEY: [u8; 32] = [3; 32];

async fn filled(inbox: &Inbox) -> Snapshot {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let snapshot = inbox.snapshot().await.expect("a snapshot");
        let rows: usize = snapshot.groups.iter().map(|group| group.rows.len()).sum();
        if rows == 9 {
            return snapshot;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the inbox did not fill"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_development_inbox_fills_with_the_workday() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let path = dir.path().join("acoro-dev.db");

    let inbox = dev_inbox(&path, KEY, false).await.expect("the inbox opens");
    let snapshot = filled(&inbox).await;
    assert_eq!(snapshot.sources.len(), 4);
    assert_eq!(snapshot.waiting, 5);
    let first: Vec<String> = snapshot
        .groups
        .iter()
        .flat_map(|group| group.rows.iter().map(|row| row.title.clone()))
        .collect();
    drop(inbox);

    // Opened again later: the same rows, nothing twice.
    let inbox = dev_inbox(&path, KEY, true)
        .await
        .expect("the inbox opens again");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let snapshot = filled(&inbox).await;
    let again: Vec<String> = snapshot
        .groups
        .iter()
        .flat_map(|group| group.rows.iter().map(|row| row.title.clone()))
        .collect();
    assert_eq!(first, again);
    let camila = snapshot
        .groups
        .iter()
        .flat_map(|group| group.rows.iter())
        .find(|row| row.title == "Camila Torres")
        .expect("Camila's chat");
    assert_eq!(camila.unread, 2);
}
