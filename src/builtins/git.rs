//! `git` / `gitw` faces (forkless delegate faces, 2026-12-13).
//!
//! GNU bash has no git builtin (no builtins/git.def); git is an
//! external command. These faces exist because the PATH routes are
//! broken on Windows: `git` resolves to Git-for-Windows' tiny
//! launcher shim and the standalone `gitw.exe` wrapper (threading
//! CREATE_NO_WINDOW onto C:\Program Files\Git\mingw64\bin\git.exe)
//! lived outside the shell as a separate binary lanes had to hunt
//! down. The faces own both names in-process:
//!   git  <args>  -> real git, inherited stdio (normal spawn)
//!   gitw <args>  -> real git, CREATE_NO_WINDOW (no console pop;
//!                    the VS Code git-extension shape from
//!                    docs/permanence-plan-20261213.md D3)
//! Resolution order: $FORKLESS_GIT override, then Git-for-Windows
//! mingw64/cmd/bin candidates (gitw.exe's own order), then PATH
//! walk skipping this binary and any gitw-stemmed candidate (no
//! wrapper-to-wrapper loops). Stdio pumps through face_out when a
//! capture/mirror context is active (timeout.rs pattern); stdin
//! mirrors feed the child instead of the empty process stdin.
//! The same bodies serve argv0 multicall: a forkless binary invoked
//! as `git`/`gitw` (main.rs) runs the face directly, so pointing
//! VS Code `git.path` at a forkless copy named gitw works with no
//! external wrapper binary at all.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Shell-form path (`/c/...`, `/cygdrive/c/...`, `C:\cygdrive\c\...`) to process form.
/// The drive letter is the second char (`/c/...`): `/` then an
/// ASCII-alphabetic drive then `/`. `/cygdrive/c/...` carries the
/// explicit `:` (`c:\...`), unlike the MSYS `/c/...` spelling whose
/// colon is implicit. Double-prefixed `X:\cygdrive\Y\...` is collapsed to `Y:\...`.
fn process_form(value: &str) -> PathBuf {
    let slash_norm = value.replace('\\', "/");
    let b = slash_norm.as_bytes();
    if b.len() >= 13
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && slash_norm[2..].starts_with("/cygdrive/")
        && b[12].is_ascii_alphabetic()
        && (b.len() == 13 || b[13] == b'/')
    {
        let drive = char::from(b[12].to_ascii_uppercase());
        let after = slash_norm[13..].trim_start_matches('/');
        return if after.is_empty() {
            PathBuf::from(format!("{drive}:\\"))
        } else {
            PathBuf::from(format!("{drive}:\\{after}").replace('/', "\\"))
        };
    }
    if let Some(rest) = value.strip_prefix("/cygdrive/") {
        let mut chars = rest.chars();
        if let (Some(drive), Some('/')) = (chars.next(), chars.next()) {
            if drive.is_ascii_alphabetic() {
                let after: String = rest.chars().skip(2).collect();
                return PathBuf::from(format!("{drive}:/{after}").replace('/', "\\"));
            }
        }
        return PathBuf::from(value);
    }
    let bytes = value.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b'/' {
        let drive = bytes[1] as char;
        let rest: String = value.chars().skip(2).collect();
        return PathBuf::from(format!("{drive}:{rest}").replace('/', "\\"));
    }
    PathBuf::from(value)
}

fn is_self_executable(path: &Path, current: &Path) -> bool {
    if path == current {
        return true;
    }
    match (path.canonicalize(), current.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => {
            let a = path.to_string_lossy().to_ascii_lowercase();
            let b = current.to_string_lossy().to_ascii_lowercase();
            !a.is_empty() && a == b
        }
    }
}

/// Ordered absolute candidates for the real git binary.
fn absolute_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(override_path) = std::env::var("FORKLESS_GIT") {
        if !override_path.is_empty() {
            out.push(process_form(&override_path));
        }
    }
    #[cfg(windows)]
    {
        let mut roots = Vec::new();
        if let Ok(pf) = std::env::var("ProgramFiles") {
            if !pf.is_empty() {
                roots.push(PathBuf::from(pf));
            }
        }
        roots.push(PathBuf::from(r"C:\Program Files"));
        for root in roots {
            out.push(root.join("Git").join("mingw64").join("bin").join("git.exe"));
            out.push(root.join("Git").join("cmd").join("git.exe"));
            out.push(root.join("Git").join("bin").join("git.exe"));
        }
    }
    #[cfg(not(windows))]
    {
        out.push(PathBuf::from("/usr/bin/git"));
        out.push(PathBuf::from("/usr/local/bin/git"));
        out.push(PathBuf::from("/opt/homebrew/bin/git"));
    }
    out
}

fn find_in_dirs(dirs: &[PathBuf], current: &Path) -> Option<PathBuf> {
    for dir in dirs {
        for name in ["git.exe", "git"] {
            let candidate = dir.join(name);
            if candidate.is_file() && !is_self_executable(&candidate, current) {
                return Some(candidate);
            }
        }
    }
    None
}

fn resolve_git() -> Option<PathBuf> {
    let current = std::env::current_exe().unwrap_or_default();
    for candidate in absolute_candidates() {
        if candidate.is_file() && !is_self_executable(&candidate, &current) {
            return Some(candidate);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = path_var
        .to_string_lossy()
        .split(if cfg!(windows) { ';' } else { ':' })
        .filter(|entry| !entry.is_empty())
        .map(process_form)
        .collect();
    find_in_dirs(&dirs, &current)
}

fn mirror_input() -> Option<Vec<u8>> {
    crate::executor::take_stdin_mirror()
        .filter(|b| !b.is_empty())
        .or_else(|| {
            std::env::var(crate::executor::FUNCTION_STDIN)
                .ok()
                .filter(|s| !s.is_empty())
                .map(|s| {
                    let off: usize = std::env::var(crate::executor::FUNCTION_STDIN_OFFSET)
                        .ok()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    s.bytes().skip(off).collect()
                })
        })
}

/// Execute against the resolved real git. `windowless` selects the
/// gitw spawn shape (CREATE_NO_WINDOW on Windows). Returns git's
/// exit code; 127 when no real git resolves, 126 on spawn failure.
pub fn execute_inner(args: &[String], windowless: bool) -> i32 {
    let name = if windowless { "gitw" } else { "git" };
    let Some(exe) = resolve_git() else {
        crate::builtins::face_out::err_line(&format!(
            "{name}: failed to run real git: not found (set FORKLESS_GIT to the git binary)"
        ));
        return 127;
    };
    let input = mirror_input();
    let pump_stdio = input.is_some() || crate::executor::stdout_capture_active();
    let mut cmd = Command::new(&exe);
    cmd.args(args);
    // Governor admission (funnel completion): the passthrough git
    // spawn leases like any external; deny fails closed (126).
    let gov_lease = match crate::governor::admit_verdict(
        crate::governor::SpawnKind::External,
        &exe.to_string_lossy(),
        &crate::governor::current_lineage(),
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
        crate::governor::AdmitVerdict::Waiting { .. } => {
            crate::builtins::face_out::err_line(&format!(
                "{name}: governor waiting (pacemaker-bucket)"
            ));
            return 126;
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            crate::builtins::face_out::err_line(&format!(
                "{name}: governor denied spawn ({})",
                reason.as_str()
            ));
            return 126;
        }
    };
    if let Some(lease) = &gov_lease {
        cmd.env(crate::governor::GOV_TOKEN_ENV, lease.token());
    }
    #[cfg(windows)]
    if windowless {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stdout(if pump_stdio {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stderr(if pump_stdio {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .spawn()
    {
        Ok(c) => {
            if let Some(lease) = &gov_lease {
                crate::governor::mark_executed(lease);
            }
            c
        }
        Err(e) => {
            crate::builtins::face_out::err_line(&format!(
                "{name}: failed to run real git at {}: {e}",
                exe.display()
            ));
            return if e.kind() == std::io::ErrorKind::NotFound {
                127
            } else {
                126
            };
        }
    };
    if let Some(bytes) = &input {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(bytes);
        }
    }
    let (pump_tx, pump_rx) = std::sync::mpsc::channel::<(bool, Vec<u8>)>();
    let mut pump_join: Vec<std::thread::JoinHandle<()>> = Vec::new();
    if pump_stdio {
        if let Some(mut so) = child.stdout.take() {
            let tx = pump_tx.clone();
            pump_join.push(std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match so.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let _ = tx.send((true, buf.iter().take(n).copied().collect()));
                        }
                    }
                }
            }));
        }
        if let Some(mut se) = child.stderr.take() {
            let tx = pump_tx.clone();
            pump_join.push(std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match se.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let _ = tx.send((false, buf.iter().take(n).copied().collect()));
                        }
                    }
                }
            }));
        }
    }
    let status = child.wait();
    for handle in pump_join {
        let _ = handle.join();
    }
    while let Ok((is_out, bytes)) = pump_rx.try_recv() {
        if is_out {
            let _ = crate::executor::write_global_stdout(&bytes);
        } else {
            let _ = crate::executor::write_global_stderr(&bytes);
        }
    }
    match status {
        // O17 (miscfox2): the wait-status owner maps the raw native
        // DWORD (wide exits, NTSTATUS faults) into the GNU 0..=255
        // vocabulary `$?` speaks — never the raw code.
        Ok(status) => crate::executor::wait_status::process_exit_status(&status),
        Err(e) => {
            crate::builtins::face_out::err_line(&format!(
                "{name}: failed to run real git at {}: {e}",
                exe.display()
            ));
            126
        }
    }
}

/// `git` face: delegate with inherited stdio.
pub fn execute(args: &[String]) -> i32 {
    execute_inner(args, false)
}

/// `gitw` face: delegate windowless (CREATE_NO_WINDOW on Windows).
pub fn execute_windowless(args: &[String]) -> i32 {
    execute_inner(args, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_form_converts_shell_paths() {
        #[cfg(windows)]
        {
            assert_eq!(
                process_form("/c/Program Files/Git/bin/git.exe"),
                PathBuf::from(r"C:\Program Files\Git\bin\git.exe")
            );
            assert_eq!(
                process_form("/cygdrive/c/Git/bin/git.exe"),
                PathBuf::from(r"C:\Git\bin\git.exe")
            );
            assert_eq!(
                process_form(r"C:\Program Files\Git\bin\git.exe"),
                PathBuf::from(r"C:\Program Files\Git\bin\git.exe")
            );
            assert_eq!(
                process_form(r"C:\cygdrive\c\Users\snackyslaptop\.ssh\config"),
                PathBuf::from(r"C:\Users\snackyslaptop\.ssh\config")
            );
            assert_eq!(
                process_form("C:/cygdrive/d/repo/file.rs"),
                PathBuf::from(r"D:\repo\file.rs")
            );
        }
    }

    #[test]
    fn find_in_dirs_skips_self_and_gitw_stem() {
        let dir = std::env::temp_dir().join(format!("forkless-git-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let git_exe = dir.join("git.exe");
        std::fs::write(&git_exe, b"x").unwrap();
        let self_path = dir.join("forkless.exe");
        std::fs::write(&self_path, b"x").unwrap();
        // git.exe found when self is a different file
        assert_eq!(
            find_in_dirs(&[dir.clone()], &self_path),
            Some(git_exe.clone())
        );
        // git.exe skipped when it IS the current exe (multicall guard)
        assert_eq!(find_in_dirs(&[dir.clone()], &git_exe), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn absolute_candidates_prefer_mingw64_on_windows() {
        #[cfg(windows)]
        {
            let candidates = absolute_candidates();
            let mingw = candidates
                .iter()
                .position(|p| p.to_string_lossy().to_ascii_lowercase().contains("mingw64"))
                .expect("mingw64 candidate present");
            let cmd = candidates
                .iter()
                .position(|p| p.to_string_lossy().to_ascii_lowercase().contains("cmd"))
                .expect("cmd candidate present");
            assert!(mingw < cmd, "mingw64 git must precede cmd git shim");
        }
    }

    #[test]
    fn git_version_delegates_when_git_present() {
        if resolve_git().is_none() {
            return; // env without git: nothing to prove
        }
        assert_eq!(execute(&["--version".into()]), 0);
        assert_eq!(execute_windowless(&["--version".into()]), 0);
    }
}
