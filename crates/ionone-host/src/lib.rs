//! ionone-host — the niubash-modeled host layer for forkless.
//!
//! The split mirrors niubash's: **semantics in the engine, host
//! integration in the front end**. The engine crate (`forkless`)
//! owns parsing, expansion, and execution behind its Session API
//! (`forkless::api`); this crate owns what a host does around a
//! session:
//!
//! - **Line input** — where the next line comes from (a terminal
//!   editor in an interactive host, an iterator in a headless one).
//! - **Prompt rendering** — the string painted before input; empty
//!   for headless/agent hosts, which never paint.
//! - **Completion candidates** — host-side completion sources layered
//!   over the engine's completer.
//! - **SHELL inheritance** — agent embeddings inherit the caller's
//!   `$SHELL` instead of guessing; when unset, the forkless binary
//!   itself is the honest fallback (it is the shell being embedded).
//!
//! Slice 3 scope: the trait surface, a working headless host, SHELL
//! inheritance, and session construction through the engine builder.
//! Interactive line editing (the reedline-class editor niubash
//! carries) is deliberately not duplicated here yet — a host with a
//! terminal implements [`HostHooks::read_line`] itself.

use std::path::PathBuf;

use ionone::api::{Session, SessionBuilder, SessionError};

/// The host surface around an engine session.
///
/// Implementors own input, prompt, and completion *presentation*;
/// all shell semantics stay in the engine. The default prompt and
/// completion implementations are the headless ones (paint nothing,
/// offer nothing), so an agent host gets correct behavior by
/// implementing only [`HostHooks::read_line`].
pub trait HostHooks {
    /// Read the next input line, or `None` at end of input.
    fn read_line(&mut self) -> Option<String>;

    /// Render the prompt for `cwd`. Headless hosts paint nothing.
    fn render_prompt(&self, cwd: &str) -> String {
        let _ = cwd;
        String::new()
    }

    /// Host-side completion candidates for `prefix`. Headless hosts
    /// offer none; the engine completer remains available through
    /// the Session API.
    fn complete(&self, prefix: &str) -> Vec<String> {
        let _ = prefix;
        Vec::new()
    }
}

/// A headless host backed by an in-memory line iterator.
///
/// This is the agent/MCP-leg shape: lines come from the embedding
/// caller, no prompt is ever painted, and end-of-input is iterator
/// exhaustion. It exists so headless embedding never needs a TTY
/// shim or a fake terminal.
pub struct HeadlessHost<I: Iterator<Item = String>> {
    lines: I,
}

impl<I: Iterator<Item = String>> HeadlessHost<I> {
    pub fn new(lines: I) -> Self {
        Self { lines }
    }
}

impl<I: Iterator<Item = String>> HostHooks for HeadlessHost<I> {
    fn read_line(&mut self) -> Option<String> {
        self.lines.next()
    }
}

/// Pure SHELL resolution: inherit the caller's `$SHELL` when set and
/// non-empty, otherwise fall back to the given executable path.
pub fn resolve_shell(env_shell: Option<String>, exe: &PathBuf) -> String {
    match env_shell {
        Some(shell) if !shell.is_empty() => shell,
        _ => exe.to_string_lossy().into_owned(),
    }
}

/// The caller's inherited `$SHELL`, if any.
pub fn inherited_shell() -> Option<String> {
    std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())
}

/// Ensure `SHELL` is set for the session about to be built:
/// inherit the caller's value, else name this executable. Returns
/// the effective value.
pub fn prepare_shell_env() -> String {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("forkless"));
    let shell = resolve_shell(inherited_shell(), &exe);
    std::env::set_var("SHELL", &shell);
    shell
}

/// Build an engine session with SHELL inheritance applied.
///
/// The host owns session *construction policy* (here: SHELL
/// inheritance); the engine owns everything the session does.
pub fn build_session() -> Result<Session, SessionError> {
    prepare_shell_env();
    SessionBuilder::default().build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_host_reads_lines_in_order_then_eof() {
        let mut host =
            HeadlessHost::new(vec!["echo a".to_string(), "echo b".to_string()].into_iter());
        assert_eq!(host.read_line().as_deref(), Some("echo a"));
        assert_eq!(host.read_line().as_deref(), Some("echo b"));
        assert_eq!(host.read_line(), None);
    }

    #[test]
    fn headless_host_paints_no_prompt_and_offers_no_completions() {
        let host = HeadlessHost::new(std::iter::empty());
        assert_eq!(host.render_prompt("/some/cwd"), "");
        assert!(host.complete("ec").is_empty());
    }

    #[test]
    fn resolve_shell_inherits_caller_shell() {
        let exe = PathBuf::from("/opt/forkless");
        assert_eq!(
            resolve_shell(Some("/bin/bash".to_string()), &exe),
            "/bin/bash"
        );
    }

    #[test]
    fn resolve_shell_falls_back_to_exe_when_unset_or_empty() {
        let exe = PathBuf::from("/opt/forkless");
        assert_eq!(resolve_shell(None, &exe), "/opt/forkless");
        assert_eq!(resolve_shell(Some(String::new()), &exe), "/opt/forkless");
    }

    #[test]
    fn build_session_constructs_an_engine_session() {
        let session = build_session().expect("headless session must build");
        drop(session);
    }
}
