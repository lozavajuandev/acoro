// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLCipher data is local. The database key and per-source grants are separate OS secrets.
use super::*;
use acoro_core::InboxConfig;
use std::path::Path;
use zeroize::ZeroizeOnDrop;

pub(crate) trait Vault: Send + Sync {
    fn read(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>>;
    fn write(&self, name: &str, data: &[u8]) -> Result<()>;
    fn delete(&self, name: &str) -> Result<()>;
}

pub(crate) struct System;
const SERVICE: &str = "com.sielio.inbox.local.v1";
fn entry(name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, name).map_err(|_| "vault")
}
impl Vault for System {
    fn read(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match entry(name)?.get_secret() {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("vault"),
        }
    }
    fn write(&self, name: &str, data: &[u8]) -> Result<()> {
        entry(name)?.set_secret(data).map_err(|_| "vault")
    }
    fn delete(&self, name: &str) -> Result<()> {
        match entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("vault"),
        }
    }
}

#[derive(serde::Serialize, Deserialize, ZeroizeOnDrop)]
pub(crate) struct Saved {
    pub target: String,
    pub secret: String,
    #[zeroize(skip)]
    pub client: Option<oauth::Client>,
    /// Whose account this is at the source. Only the same one may sign in again over it.
    #[serde(default)]
    pub who: Option<String>,
}
impl Saved {
    fn get(vault: &dyn Vault, provider: Provider) -> Result<Self> {
        let bytes = vault.read(&provider.spec().id)?.ok_or("missing")?;
        serde_json::from_slice(&bytes).map_err(|_| "vault")
    }
    pub fn save(&self, vault: &dyn Vault, provider: Provider) -> Result<()> {
        let bytes = Zeroizing::new(serde_json::to_vec(self).map_err(|_| "vault")?);
        vault.write(&provider.spec().id, &bytes)
    }
}

fn db_key(vault: &dyn Vault, exists: bool) -> Result<Zeroizing<[u8; 32]>> {
    let mut key = Zeroizing::new([0; 32]);
    match vault.read("database")? {
        Some(data) if data.len() == 32 => key.copy_from_slice(&data),
        None if !exists => {
            getrandom::fill(&mut *key).map_err(|_| "vault")?;
            vault.write("database", &*key)?;
        }
        _ => return Err("vault"),
    }
    Ok(key)
}

impl Connections {
    pub async fn open(dir: &Path) -> Result<(Self, Inbox)> {
        Self::open_with(dir, Arc::new(System)).await
    }
    pub(crate) async fn open_with(dir: &Path, vault: Arc<dyn Vault>) -> Result<(Self, Inbox)> {
        // The files are encrypted. Other users of the computer do not need to list them either.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
                .map_err(|_| "local")?;
        }
        let path = dir.join("inbox.db");
        let guard = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("inbox.lock"))
            .map_err(|_| "local")?;
        guard.try_lock().map_err(|_| "locked")?;
        let key = db_key(&*vault, path.try_exists().map_err(|_| "local")?)?;
        let inbox = Inbox::open(InboxConfig::new(path, *key))
            .await
            .map_err(|_| "local")?;
        let mut accounts = HashMap::new();
        for source in inbox.snapshot().await.map_err(|_| "local")?.sources {
            let provider = Provider::ALL
                .into_iter()
                .find(|p| p.spec().id == source.account_id)
                .ok_or("local")?;
            // Keep the cache available if the user removed this credential in the OS.
            let saved = match Saved::get(&*vault, provider) {
                Ok(s) => s,
                Err("missing") => continue,
                Err(e) => return Err(e),
            };
            let live = Arc::new(Live::new(
                provider,
                saved.target.clone(),
                if saved.client.is_some() {
                    "pending".into()
                } else {
                    saved.secret.clone()
                },
            )?);
            if provider.chat() {
                let messages = inbox
                    .resume_model(&source.account_id)
                    .await
                    .map_err(|_| "local")?;
                let mut history = vec![];
                for m in messages {
                    if m.from_me && m.outbox == Some(acoro_core::OutboxState::Sent) {
                        history.push(json!({"role":"user","content":m.text}));
                    } else if !m.from_me && history.last().is_some_and(|v| v["role"] == "user") {
                        history.push(json!({"role":"assistant","content":m.text}));
                    }
                }
                *live.turns.lock().await = history.split_off(history.len().saturating_sub(16));
            }
            *live.initial.lock().await = Some(vec![]);
            inbox
                .register_account(provider.spec(), live.clone())
                .await
                .map_err(|_| "local")?;
            accounts.insert(provider, Slot::new(live, saved, None));
        }
        Ok((
            Self {
                accounts: Mutex::new(accounts),
                vault,
                _guard: guard,
                pending: Mutex::new(None),
                choice: Mutex::new(None),
            },
            inbox,
        ))
    }
}

#[cfg(test)]
pub(crate) use tests::{Memory, reopen};
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    pub(crate) struct Memory(std::sync::Mutex<HashMap<String, Vec<u8>>>);
    impl Memory {
        pub fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = self.0.lock().unwrap().keys().cloned().collect();
            names.sort();
            names
        }
        /// Edits a saved credential, as if the provider had changed its mind.
        pub fn swap(&self, name: &str, old: &str, new: &str) {
            let mut all = self.0.lock().unwrap();
            let text = String::from_utf8(all[name].clone()).unwrap();
            all.insert(name.into(), text.replace(old, new).into_bytes());
        }
    }
    impl Vault for Memory {
        fn read(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .get(name)
                .cloned()
                .map(Zeroizing::new))
        }
        fn write(&self, name: &str, data: &[u8]) -> Result<()> {
            self.0.lock().unwrap().insert(name.into(), data.to_vec());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<()> {
            self.0.lock().unwrap().remove(name);
            Ok(())
        }
    }
    /// Opens an inbox that was just closed. A program that another test is starting keeps a copy
    /// of the lock until it runs, so this waits for a moment.
    pub(crate) async fn reopen(dir: &Path, vault: Arc<Memory>) -> Result<(Connections, Inbox)> {
        for _ in 0..100 {
            match Connections::open_with(dir, vault.clone()).await {
                Err("locked") => tokio::time::sleep(std::time::Duration::from_millis(20)).await,
                opened => return opened,
            }
        }
        Err("locked")
    }
    #[test]
    #[ignore = "requires a local unlocked OS credential store"]
    fn system_keyring_round_trip() {
        let name = format!("test-{:x}", getrandom::u64().unwrap());
        assert!(System.read(&name).unwrap().is_none());
        let mut data = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut *data).unwrap();
        System.write(&name, &*data).unwrap();
        let first = System.read(&name);
        let update = System.write(&name, b"fictional");
        let second = System.read(&name);
        System.delete(&name).unwrap();
        assert!(first.unwrap().unwrap().as_slice() == *data);
        update.unwrap();
        assert!(second.unwrap().unwrap().as_slice() == b"fictional");
        assert!(System.read(&name).unwrap().is_none());
    }

    #[tokio::test]
    async fn encrypted_restart_no_network_and_removal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let vault = Arc::new(Memory::default());
        let (sources, inbox) = Connections::open_with(path, vault.clone()).await.unwrap();
        assert!(matches!(
            Connections::open_with(path, vault.clone()).await,
            Err("locked")
        ));
        let p = Provider::Slack;
        let saved = Saved {
            target: "C123456".into(),
            secret: "fictional-credential".into(),
            client: None,
            who: None,
        };
        let live = Live::new(p, saved.target.clone(), saved.secret.clone()).unwrap();
        let batch = vec![
            conversation("a", ConversationKind::Group, "Sample"),
            message(
                "a",
                "1",
                "Sample",
                "Apricot",
                &jiff::Timestamp::now().to_string(),
            ),
        ];
        sources
            .register(
                &inbox,
                live,
                saved,
                None,
                Batch {
                    events: batch,
                    ..Batch::default()
                },
            )
            .await
            .unwrap();
        drop(inbox);
        drop(sources);
        for f in std::fs::read_dir(path).unwrap() {
            let data = std::fs::read(f.unwrap().path()).unwrap();
            for marker in ["SQLite format", "Apricot", "fictional-credential"] {
                assert!(!data.windows(marker.len()).any(|s| s == marker.as_bytes()));
            }
        }
        let (sources, inbox) = reopen(path, vault.clone()).await.unwrap();
        assert_eq!(inbox.search("Apricot", 10).await.unwrap().len(), 1);
        sources.remove(&inbox, p).await.unwrap();
        assert!(vault.read("live-slack").unwrap().is_none());
        drop(inbox);
        drop(sources);
        let (sources, inbox) = reopen(path, vault.clone()).await.unwrap();
        assert!(inbox.search("Apricot", 10).await.unwrap().is_empty());
        assert!(inbox.snapshot().await.unwrap().sources.is_empty());
        drop(sources);
        drop(inbox);
        vault.delete("database").unwrap();
        assert!(matches!(reopen(path, vault.clone()).await, Err("vault")));
        assert!(vault.read("database").unwrap().is_none());
    }
}
