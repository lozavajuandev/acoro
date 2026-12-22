// SPDX-License-Identifier: GPL-3.0-or-later
//! Interactive clients own their sign-in, approvals and history. The webview can
//! select a client and a mode, but never supply a program or a command line.
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};
use tauri::{Manager, State, WebviewWindow, ipc::Channel};

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Codex,
    Claude,
}

impl Agent {
    fn path(self, home: &Path) -> Option<PathBuf> {
        let name = match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        };
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        [
            home.join(".local/bin"),
            home.join(".cargo/bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin"),
        ]
        .into_iter()
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
    }
    fn arguments(self, resume: bool) -> &'static [&'static str] {
        match (self, resume) {
            (_, false) => &[],
            (Self::Claude, true) => &["--resume"],
            (Self::Codex, true) => &["resume", "--all"],
        }
    }
}

fn access(window: &WebviewWindow) -> Result<PathBuf> {
    if window.label() != crate::window::LABEL
        || window
            .try_state::<acoro_connector_live::Connections>()
            .is_none()
    {
        return Err("invalid");
    }
    window.path().home_dir().map_err(|_| "local")
}

struct Session {
    pty: Box<dyn MasterPty + Send>,
    input: std::sync::mpsc::SyncSender<String>,
    child: Box<dyn Child + Send + Sync>,
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
    }
}
#[derive(Default)]
pub struct Agents {
    next: AtomicU32,
    sessions: Arc<Mutex<HashMap<u32, Session>>>,
}
impl Agents {
    pub fn running(&self) -> bool {
        self.sessions.lock().is_ok_and(|s| !s.is_empty())
    }
    pub fn clear(&self) {
        if let Ok(mut s) = self.sessions.lock() {
            s.clear()
        }
    }
}
fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(30, 500),
        rows: rows.clamp(8, 200),
        pixel_height: 0,
        pixel_width: 0,
    }
}
fn command(program: &Path, dir: &Path, args: &[&str]) -> CommandBuilder {
    let mut cmd = CommandBuilder::new(program);
    cmd.args(args);
    cmd.cwd(dir);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("TERM_PROGRAM", "Sielio Inbox");
    // Do not inject developer API keys into an interactive subscription session.
    for key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CODEX_API_KEY",
        "CODEX_THREAD_ID",
        "CLAUDECODE",
    ] {
        cmd.env_remove(key);
    }
    if let Some(parent) = program.parent() {
        let mut paths = vec![
            parent.to_owned(),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
        paths.extend(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|p| p.is_absolute()),
        );
        if let Ok(path) = std::env::join_paths(paths) {
            cmd.env("PATH", path);
        }
    }
    cmd
}
fn spawn(cmd: CommandBuilder, initial: PtySize) -> Result<(Session, Box<dyn Read + Send>)> {
    let pair = native_pty_system().openpty(initial).map_err(|_| "pty")?;
    let reader = pair.master.try_clone_reader().map_err(|_| "pty")?;
    let mut writer = pair.master.take_writer().map_err(|_| "pty")?;
    let child = pair.slave.spawn_command(cmd).map_err(|_| "launch")?;
    // Keep writes to a stalled client off the app thread.
    let (input, queue) = std::sync::mpsc::sync_channel::<String>(32);
    std::thread::spawn(move || {
        for text in queue {
            if writer
                .write_all(text.as_bytes())
                .and_then(|_| writer.flush())
                .is_err()
            {
                break;
            }
        }
    });
    Ok((
        Session {
            pty: pair.master,
            input,
            child,
        },
        reader,
    ))
}
#[tauri::command]
pub fn agent_clients(window: WebviewWindow) -> Result<serde_json::Value> {
    let home = access(&window)?;
    Ok(
        serde_json::json!({"codex":Agent::Codex.path(&home).is_some(),"claude":Agent::Claude.path(&home).is_some(),"folders":cfg!(target_os="macos")}),
    )
}
/// The folder a new session works in: the one the person picks, or one of its own.
async fn folder(home: &Path, pick: bool) -> Result<PathBuf> {
    if !pick {
        let dir = home.join("Sielio");
        std::fs::create_dir_all(&dir).map_err(|_| "local")?;
        return Ok(dir);
    }
    #[cfg(target_os = "macos")]
    {
        let picked = rfd::AsyncFileDialog::new().pick_folder().await;
        Ok(picked.ok_or("cancelled")?.path().to_owned())
    }
    #[cfg(not(target_os = "macos"))]
    Err("invalid")
}
#[derive(Deserialize)]
pub struct Start {
    agent: Agent,
    resume: bool,
    folder: bool,
    /// Go on with the session of this conversation instead.
    conversation: Option<String>,
    cols: u16,
    rows: u16,
}
#[tauri::command]
pub async fn agent_start(
    window: WebviewWindow,
    state: State<'_, Agents>,
    request: Start,
    output: Channel<Option<Vec<u8>>>,
) -> Result<u32> {
    let home = access(&window)?;
    let cmd = if let Some(id) = &request.conversation {
        let session = crate::inbox::session(window.app_handle(), id).await;
        // It may have been opened somewhere else since the button was shown.
        let resume = session.ok().flatten().and_then(|s| s.resume);
        let (program, args) = resume.ok_or("closed")?;
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        command(Path::new(&program), &home, &args)
    } else {
        let exe = request.agent.path(&home).ok_or("missing")?;
        let dir = folder(&home, request.folder).await?;
        command(&exe, &dir, request.agent.arguments(request.resume))
    };
    let sessions = state.sessions.clone();
    let id = state.next.fetch_add(1, Ordering::Relaxed);
    let mut map = sessions.lock().map_err(|_| "local")?;
    if map.len() >= 8 {
        return Err("limit");
    }
    let (session, mut reader) = spawn(cmd, size(request.cols, request.rows))?;
    map.insert(id, session);
    drop(map);
    std::thread::spawn(move || {
        let mut disconnected = false;
        let mut buf = [0; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if output.send(Some(buf[..n].to_vec())).is_err() {
                        disconnected = true;
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let finished = sessions.lock().ok().and_then(|mut map| map.remove(&id));
        if let Some(mut session) = finished {
            if disconnected {
                let _ = session.child.kill();
            }
            let _ = session.child.wait();
        }
        let _ = output.send(None);
    });
    Ok(id)
}

#[tauri::command]
pub fn agent_input(
    window: WebviewWindow,
    state: State<'_, Agents>,
    id: u32,
    data: String,
) -> Result<()> {
    access(&window)?;
    if data.len() > 262144 {
        return Err("limit");
    }
    let sessions = state.sessions.lock().map_err(|_| "local")?;
    sessions
        .get(&id)
        .ok_or("closed")?
        .input
        .try_send(data)
        .map_err(|_| "closed")
}
#[tauri::command]
pub fn agent_resize(
    window: WebviewWindow,
    state: State<'_, Agents>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<()> {
    access(&window)?;
    state
        .sessions
        .lock()
        .map_err(|_| "local")?
        .get(&id)
        .ok_or("closed")?
        .pty
        .resize(size(cols, rows))
        .map_err(|_| "closed")
}
#[tauri::command]
pub fn agent_close(window: WebviewWindow, state: State<'_, Agents>, id: u32) -> Result<()> {
    access(&window)?;
    let stopped = state.sessions.lock().map_err(|_| "local")?.remove(&id);
    if let Some(mut s) = stopped {
        let _ = s.child.kill();
        std::thread::spawn(move || {
            let _ = s.child.wait();
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_are_fixed_and_do_not_include_a_prompt() {
        assert_eq!(Agent::Claude.arguments(true), ["--resume"]);
        assert_eq!(Agent::Codex.arguments(true), ["resume", "--all"]);
        assert!(Agent::Codex.arguments(false).is_empty());
        assert!(serde_json::from_str::<Agent>("\"other\"").is_err());
        assert!(size(0, 0).rows >= 8);
    }
    #[cfg(unix)]
    #[test]
    #[ignore = "requires both official CLI clients installed"]
    fn installed_clients_respond_in_a_pty_without_a_prompt() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        for agent in [Agent::Codex, Agent::Claude] {
            let path = agent.path(&home).unwrap();
            let (mut session, mut stream) =
                spawn(command(&path, Path::new("/"), &["--version"]), size(80, 24)).unwrap();
            let mut buf = [0; 1024];
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0 && buf[..n].iter().any(u8::is_ascii_digit));
            assert!(session.child.wait().unwrap().success());
        }
    }

    #[cfg(unix)]
    #[test]
    fn interactive_transport_can_read_write_and_resize() {
        let (mut session, mut stream) = spawn(
            command(Path::new("/bin/cat"), Path::new("/"), &[]),
            size(80, 24),
        )
        .unwrap();
        session.pty.resize(size(100, 28)).unwrap();
        session.input.send("example\n".into()).unwrap();
        let mut line = [0; 7];
        stream.read_exact(&mut line).unwrap();
        assert_eq!(&line, b"example");
        session.child.kill().unwrap();
        session.child.wait().unwrap();
    }
}
