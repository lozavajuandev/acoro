// SPDX-License-Identifier: GPL-3.0-or-later
//! The one account of the Sielio suite: a name and an email. It is optional and apart from the
//! sources: it never carries a message, a source or a credential.
use super::*;
use oauth2::{CsrfToken, PkceCodeChallenge};
use std::{
    io::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::watch;
use url::Url;

const SERVICE: &str = "https://sielio-account.sielio.workers.dev";
/// The name of its session in the system keyring.
const NAME: &str = "sielio";
/// The service gives the person this long to finish in the browser.
const VISIT: Duration = Duration::from_secs(900);

#[derive(Clone, Debug, PartialEq, serde::Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub email: String,
}

#[derive(Default)]
struct Session {
    person: Option<Person>,
    /// Read from the keyring only when the service needs it.
    token: Option<Zeroizing<String>>,
}

pub struct Sielio {
    /// The name and the email, to greet the person without asking the keyring at every start.
    file: PathBuf,
    vault: Arc<dyn Vault>,
    session: Mutex<Session>,
    /// The sign-in in progress. It ends when this is dropped or replaced.
    attempt: Mutex<Option<watch::Sender<()>>>,
}

impl Sielio {
    pub fn open(dir: &Path) -> Self {
        Self::open_with(dir, Arc::new(vault::System))
    }
    pub(crate) fn open_with(dir: &Path, vault: Arc<dyn Vault>) -> Self {
        let file = dir.join("sielio.json");
        let person = std::fs::read(&file)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok());
        Self {
            file,
            vault,
            session: Mutex::new(Session {
                person,
                token: None,
            }),
            attempt: Mutex::default(),
        }
    }
    pub async fn person(&self) -> Option<Person> {
        self.session.lock().await.person.clone()
    }

    /// Goes through the browser. Asking again starts over.
    pub async fn enter(&self) -> Result<Person> {
        let (tx, mut rx) = watch::channel(());
        *self.attempt.lock().await = Some(tx);
        let (token, person) = tokio::select! {
            biased;
            _ = rx.changed() => return Err("cancelled"),
            entry = tokio::time::timeout(VISIT, visit()) => entry.map_err(|_| "timeout")??,
        };
        let mut session = self.session.lock().await;
        self.vault.write(NAME, token.as_bytes())?;
        self.keep(&person)?;
        *session = Session {
            person: Some(person.clone()),
            token: Some(token),
        };
        Ok(person)
    }
    pub async fn cancel(&self) {
        self.attempt.lock().await.take();
    }

    /// The name may have changed on the web, or this session may be closed there. Without a
    /// connection nothing changes.
    pub async fn check(&self) -> Result<Option<Person>> {
        let token = {
            let mut session = self.session.lock().await;
            if session.person.is_none() {
                return Ok(None);
            }
            match self.token(&mut session)? {
                Some(token) => token,
                None => {
                    self.forget(&mut session)?;
                    return Ok(None);
                }
            }
        };
        let request = http::client()?
            .get(format!("{SERVICE}/v1/account"))
            .bearer_auth(token.as_str());
        let answer = http::response(request).await;
        let mut session = self.session.lock().await;
        // The person left or signed in again meanwhile: the answer is about another session.
        if session.token.as_ref() != Some(&token) {
            return Ok(session.person.clone());
        }
        match answer {
            Ok(data) => {
                let person = serde_json::from_value(data).map_err(|_| "format")?;
                if session.person.as_ref() != Some(&person) {
                    self.keep(&person)?;
                    session.person = Some(person);
                }
                Ok(session.person.clone())
            }
            Err("auth") => {
                self.forget(&mut session)?;
                Err("closed")
            }
            Err(error) => Err(error),
        }
    }

    /// It leaves this computer even without a connection. The other end expires by itself.
    pub async fn leave(&self) -> Result<()> {
        let token = {
            let mut session = self.session.lock().await;
            let token = self.token(&mut session).ok().flatten();
            self.forget(&mut session)?;
            token
        };
        if let Some(token) = token {
            let request = http::client()?
                .delete(format!("{SERVICE}/v1/session"))
                .bearer_auth(token.as_str());
            tokio::spawn(async move { drop(request.send().await) });
        }
        Ok(())
    }
    /// Where the person changes their name, closes other sessions or deletes the account.
    pub fn manage(&self) -> Result<()> {
        oauth::open(SERVICE)
    }

    fn token(&self, session: &mut Session) -> Result<Option<Zeroizing<String>>> {
        if session.token.is_none() {
            session.token = self
                .vault
                .read(NAME)?
                .and_then(|raw| Some(Zeroizing::new(std::str::from_utf8(&raw).ok()?.to_owned())));
        }
        Ok(session.token.clone())
    }
    fn keep(&self, person: &Person) -> Result<()> {
        let raw = serde_json::to_vec(person).map_err(|_| "local")?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&self.file)
            .and_then(|mut file| file.write_all(&raw))
            .map_err(|_| "local")
    }
    fn forget(&self, session: &mut Session) -> Result<()> {
        self.vault.delete(NAME)?;
        *session = Session::default();
        match std::fs::remove_file(&self.file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err("local"),
            _ => Ok(()),
        }
    }
}

/// One trip to the browser and back. The page never sees the verifier and the app never sees
/// what the person typed.
async fn visit() -> Result<(Zeroizing<String>, Person)> {
    let (listener, port) = oauth::listen(0).await?;
    let redirect = format!("http://127.0.0.1:{port}/");
    let state = CsrfToken::new_random();
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let entrance = Url::parse_with_params(
        &format!("{SERVICE}/entrar"),
        [
            ("app", "inbox"),
            ("redirect_uri", &redirect),
            ("state", state.secret()),
            ("code_challenge", challenge.as_str()),
        ],
    )
    .map_err(|_| "invalid")?;
    oauth::open(entrance.as_str())?;
    let code = oauth::receive(listener, &redirect, state.secret()).await?;
    let request = http::client()?
        .post(format!("{SERVICE}/v1/token"))
        .json(&json!({"code": code, "verifier": verifier.secret(), "redirect_uri": redirect}));
    #[derive(Deserialize)]
    struct Entry {
        token: String,
        account: Person,
    }
    let entry: Entry =
        serde_json::from_value(http::response(request).await?).map_err(|_| "format")?;
    let token = Zeroizing::new(entry.token);
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("format");
    }
    Ok((token, entry.account))
}
