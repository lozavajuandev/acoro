// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the agents work: this computer, or another one the person already enters with SSH.
//! Both run the same fixed commands. Inbox keeps no key and asks for no password: SSH does it.
use super::*;
use std::process::Stdio;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

/// The name of this computer in a list of them.
pub const HERE: &str = "local";
const MOST: usize = 5;
/// More than any answer of `claude.pl`, which stops much earlier.
const LARGEST: u64 = 96 * 1024 * 1024;
/// An app opened from the Finder does not get the folders of the person's shell.
const PATHS: &str =
    r#"exec env PATH="$HOME/.local/bin:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH""#;

#[derive(Clone, PartialEq, Eq)]
pub struct Machine(String);
impl Machine {
    /// This computer and the ones in `target`, by the name each has for SSH.
    pub fn list(target: &str) -> Result<Vec<Self>> {
        let mut all = vec![Self(HERE.into())];
        for name in target.split([',', ' ']).filter(|s| !s.is_empty()) {
            if !valid(name) {
                return Err("machine_name");
            }
            if !all.iter().any(|m| m.0 == name) {
                all.push(Self(name.into()));
            }
        }
        if all.len() > MOST {
            return Err("machine_name");
        }
        Ok(all)
    }
    /// The list as one text, the way it is saved.
    pub fn join(all: &[Self]) -> String {
        let names: Vec<_> = all.iter().map(|m| m.0.as_str()).collect();
        names.join(",")
    }
    pub fn name(&self) -> &str {
        &self.0
    }
    pub fn here(&self) -> bool {
        self.0 == HERE
    }
    /// The program and its arguments that run a line of ours in the shell of that computer.
    pub fn shell(&self, line: &str, terminal: bool) -> (String, Vec<String>) {
        if self.here() {
            return ("/bin/sh".into(), vec!["-c".into(), line.into()]);
        }
        let ssh = if cfg!(unix) { "/usr/bin/ssh" } else { "ssh" };
        let mut args = vec!["-o", "ConnectTimeout=8", "-o", "ClearAllForwardings=yes"];
        if terminal {
            args.push("-t");
        } else {
            args.extend(["-T", "-o", "BatchMode=yes", "-o", "ServerAliveInterval=5"]);
        }
        // Nothing after `--` is read as an option.
        args.extend(["--", &self.0, line]);
        (ssh.into(), args.into_iter().map(str::to_owned).collect())
    }
    pub fn command(&self, program: &str) -> Command {
        let line = with_paths(program);
        #[cfg(not(all(test, unix)))]
        let home = std::env::home_dir();
        // In the tests a computer is a folder of this one.
        #[cfg(all(test, unix))]
        let home = e2e::home(&self.0);
        let (program, args) = match cfg!(test) && home.is_some() {
            true => Self(HERE.into()).shell(&line, false),
            false => self.shell(&line, false),
        };
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if let Some(home) = home {
            command.current_dir(&home).env("HOME", home);
        }
        command
    }
    /// Runs a program to its end.
    pub async fn run(&self, program: &str, input: &[u8]) -> Result<Vec<u8>> {
        match self.talk(program, input).await? {
            (answer, true) => Ok(answer),
            _ => Err("machine"),
        }
    }
    /// What a program answered, and whether it ended well.
    pub async fn talk(&self, program: &str, input: &[u8]) -> Result<(Vec<u8>, bool)> {
        let mut child = self.command(program).spawn().map_err(|_| "machine")?;
        let mut stdin = child.stdin.take().ok_or("machine")?;
        let mut stdout = child.stdout.take().ok_or("machine")?.take(LARGEST);
        let mut answer = vec![];
        let (_, read) = tokio::join!(
            async move {
                // A program that ends early says so with its status.
                let _ = stdin.write_all(input).await;
            },
            stdout.read_to_end(&mut answer),
        );
        read.map_err(|_| "machine")?;
        let status = child.wait().await.map_err(|_| "machine")?;
        Ok((answer, status.success()))
    }
}
pub fn with_paths(program: &str) -> String {
    format!("{PATHS} {program}")
}
fn valid(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._@".contains(&b))
}
/// A text as one word of a shell, whatever it has inside.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_machine_is_a_name_and_never_an_option_or_a_command() {
        let names = |target| Machine::list(target).map(|all| Machine::join(&all));
        assert_eq!(names("").unwrap(), "local");
        assert_eq!(
            names("studio, me@desk.local  studio").unwrap(),
            "local,studio,me@desk.local"
        );
        assert_eq!(names("local,studio").unwrap(), "local,studio");
        for bad in [
            "-oProxyCommand=touch",
            "a;b",
            "$(id)",
            "a/b",
            "`id`",
            "a\nb",
            "'a'",
            "a b c d e f",
        ] {
            assert!(names(bad).is_err(), "{bad}");
        }
        let all = Machine::list("studio").unwrap();
        let (program, args) = all[1].shell("perl -", false);
        assert!(program.ends_with("ssh"));
        assert_eq!(args[args.len() - 3..], ["--", "studio", "perl -"]);
        assert!(args.contains(&"BatchMode=yes".to_owned()));
    }
    #[cfg(unix)]
    #[test]
    fn a_folder_with_quotes_stays_one_word() {
        let odd = "/tmp/it's $(id) `id` \"x\"";
        let line = format!("printf %s {}", quoted(odd));
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &line])
            .output()
            .unwrap();
        assert_eq!(out.stdout, odd.as_bytes());
    }
}
