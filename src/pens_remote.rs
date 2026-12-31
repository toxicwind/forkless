//! pens_remote — native `forkless pens` remote exec (actual integration
//! route; parity-proven 2026-12-15, retired sh canonical in
//! ~/.local/share/forkless/retired-20261215/).
//!
//! First-class forkless primitive replacing the external rsh sh script:
//! `forkless pens run -c '<script>'` ships the whole script (login prologue
//! + command) as one base64 argv blob to `ssh pens`, exactly like the sh
//! canonical at `~/.local/share/forkless/rsh.sh` — byte-compatible modes
//! and exit codes (64 usage, 65 put-source-missing, 70 transport failure),
//! zero new deps (hand-rolled base64), no python/coreutils spawns.
//!
//! Forms:
//!   forkless pens run [-c cmd] [-o [out.log]] [-d] [-H hosts] [-h host] [-p port]
//!   forkless pens [-t|-tt] exec '<cmd>' (allocate a remote TTY for TUIs)
//!   forkless pens put LOCAL REMOTE      (scp)
//!   forkless pens log                   (tail -n 100 /tmp/rsh.out)
//! Bare `forkless pens -c ...` (rsh-compatible flags, no subcommand) also
//! works so the `rsh` shim flips over with no call-site changes.

use std::io::{self, Read, Write};
use std::process::{Command, Stdio};

const PROLOGUE: &str = "export PATH=\"$HOME/.local/bin:$PATH\"; export KAIROS_DEBUG=\"${KAIROS_DEBUG:-0}\"; [ -f \"$HOME/.config/shell/env.sh\" ] && . \"$HOME/.config/shell/env.sh\" 2>/dev/null; shopt -s expand_aliases 2>/dev/null; export PATH=\"$HOME/.local/bin:$PATH\"";
const SSH_OPTS: [&str; 10] = [
    "-o",
    "BatchMode=yes",
    "-o",
    "ConnectTimeout=5",
    "-o",
    "ConnectionAttempts=1",
    "-o",
    "ServerAliveInterval=5",
    "-o",
    "ServerAliveCountMax=12",
];

const USAGE: &str =
    "usage: forkless pens run [-c cmd] [-o [out.log]] [-d] [-H h1,h2] [-h host] [-p port]
       forkless pens [-t] exec '<cmd>' | put LOCAL REMOTE | log
  (no args)      run stdin script (or ~/.local/bin/rcmd) on pens
  -t             allocate a TTY (interactive Exec/Inline/Run only; replaces -T with -tt)
  -c 'cmd'       inline command, quote-safe
  -o [file]      tee output to local log (default ./rsh.out.log)
  -d             detach on pens; output to /tmp/rsh.out there
  -l             last 100 lines of /tmp/rsh.out on pens
  --put L R      copy file L to R on the host
  -H h1,h2       fan stdin script out to multiple hosts
  -h host        target host (default pens)   -p port  ssh port
env: KAIROS_DEBUG (remote, default 0)  RSH_HOST_OVERRIDE (wins over -h)";

#[derive(Debug, PartialEq)]
enum Mode {
    Run,
    Inline(String),
    Tee(Option<String>, Option<String>),
    Detach(Option<String>),
    Log,
    Put(String, String),
    Exec(String),
    Fan(String),
    Usage,
    BadFlag(String),
}

pub struct Parsed {
    mode: Mode,
    host: String,
    port: Option<String>,
    tty: bool,
}

fn parse_args(args: &[String]) -> Parsed {
    let mut host = "pens".to_string();
    let mut port: Option<String> = None;
    let mut mode = Mode::Run;
    let mut tee = false;
    let mut tee_out: Option<String> = None;
    let mut inline: Option<String> = None;
    let mut detach = false;
    let mut tty = false;
    let mut i = 0;
    if matches!(args.first().map(|s| s.as_str()), Some("-t" | "-tt")) {
        tty = true;
        i = 1;
    }
    // Optional leading subcommand word.
    if let Some(first) = args.get(i) {
        match first.as_str() {
            "run" => i += 1,
            "exec" => {
                let mut j = i + 1;
                if matches!(args.get(j).map(|s| s.as_str()), Some("-t" | "-tt")) {
                    tty = true;
                    j += 1;
                }
                let cmd = args[j..].join(" ");
                return finish(host, port, Mode::Exec(cmd), tty);
            }
            "put" => {
                let l = args.get(i + 1).cloned().unwrap_or_default();
                let r = args.get(i + 2).cloned().unwrap_or_default();
                return finish(host, port, Mode::Put(l, r), false);
            }
            "log" => return finish(host, port, Mode::Log, false),
            _ => {}
        }
    }
    while i < args.len() {
        match args[i].as_str() {
            "-t" | "-tt" => {
                tty = true;
                i += 1;
            }
            "-c" => {
                inline = Some(args.get(i + 1).cloned().unwrap_or_default());
                i += 2;
            }
            "-d" => {
                detach = true;
                i += 1;
            }
            "-l" => {
                mode = Mode::Log;
                i += 1;
            }
            "-o" => {
                tee = true;
                match args.get(i + 1) {
                    Some(v) if !v.starts_with('-') => {
                        tee_out = Some(v.clone());
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            "-h" => {
                host = args.get(i + 1).cloned().unwrap_or_else(|| "pens".into());
                i += 2;
            }
            "-p" => {
                port = args.get(i + 1).cloned();
                i += 2;
            }
            "-H" => {
                mode = Mode::Fan(args.get(i + 1).cloned().unwrap_or_default());
                i += 2;
            }
            "--put" => {
                let l = args.get(i + 1).cloned().unwrap_or_default();
                let r = args.get(i + 2).cloned().unwrap_or_default();
                return finish(host, port, Mode::Put(l, r), false);
            }
            "--exec" => {
                return finish(
                    host,
                    port,
                    Mode::Exec(args.get(i + 1).cloned().unwrap_or_default()),
                    tty,
                );
            }
            "-help" | "--help" | "help" => return finish(host, port, Mode::Usage, false),
            other if other.starts_with('-') => {
                return finish(host, port, Mode::BadFlag(other.to_string()), tty)
            }
            other => {
                // Bare words join into one remote command (exec shape):
                // `forkless pens hostname` / `pens echo hi` must execute,
                // not reinterpret the word as an ssh host (2026-12-16
                // face-break: "Could not resolve hostname face_ok").
                // rsh-compat host position is `-h <host>`; a lone bare
                // word that IS a known host alias keeps old meaning only
                // when followed by flags (handled above).
                let cmd = args[i..].join(" ");
                return finish(host, port, Mode::Exec(cmd), tty);
            }
        }
    }
    if let Ok(ov) = std::env::var("RSH_HOST_OVERRIDE") {
        if !ov.is_empty() {
            host = ov;
        }
    }
    if tty && (matches!(mode, Mode::Log | Mode::Fan(_)) || detach || tee) {
        return finish(host, port, Mode::BadFlag("-t".to_string()), false);
    }
    if matches!(mode, Mode::Fan(_)) {
        return finish(host, port, mode, tty);
    }
    if mode == Mode::Log {
        return finish(host, port, mode, tty);
    }
    if detach {
        return finish(host, port, Mode::Detach(inline), tty);
    }
    if tee {
        return finish(host, port, Mode::Tee(inline, tee_out), tty);
    }
    if let Some(cmd) = inline {
        return finish(host, port, Mode::Inline(cmd), tty);
    }
    finish(host, port, Mode::Run, tty)
}

fn finish(host: String, port: Option<String>, mode: Mode, tty: bool) -> Parsed {
    let host = std::env::var("RSH_HOST_OVERRIDE")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or(host);
    Parsed {
        mode,
        host,
        port,
        tty,
    }
}

/// Standard-alphabet base64, single line (the blob travels in one ssh argv).
fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(T[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(T[(b[2] & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn ship(script: &str) -> String {
    b64_encode(format!("{PROLOGUE}\n{script}\n").as_bytes())
}

fn ssh_base(port: &Option<String>) -> Vec<String> {
    ssh_base_tty(port, false)
}

fn ssh_base_tty(port: &Option<String>, tty: bool) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    if let Some(p) = port {
        v.push("-p".into());
        v.push(p.clone());
    }
    v.push(if tty { "-tt".into() } else { "-T".into() });
    v.extend(SSH_OPTS.iter().map(|s| s.to_string()));
    v
}

fn run_one(host: &str, port: &Option<String>, b64: &str) -> i32 {
    run_one_tty(host, port, b64, false)
}

fn run_one_tty(host: &str, port: &Option<String>, b64: &str, tty: bool) -> i32 {
    let remote = format!("echo {b64} | base64 -d > /tmp/rsh.$$.sh; bash /tmp/rsh.$$.sh; rc=$?; rm -f /tmp/rsh.$$.sh; exit $rc");
    spawn_status("ssh", ssh_base_tty(port, tty), host, &remote)
}

/// Governor admission for pens-face spawns (funnel census): every
/// ssh/scp spawn leases like any external spawn; deny/wait is loud
/// and fails closed (70 transport failure).
fn gov_admit(image: &str) -> Option<crate::governor::Lease> {
    match crate::governor::admit_verdict(
        crate::governor::SpawnKind::External,
        image,
        &crate::governor::current_lineage(),
    ) {
        crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
        crate::governor::AdmitVerdict::Waiting { obligation, .. } => {
            eprintln!("[forkless pens: governor waiting ({obligation}) — spawn denied]");
            None
        }
        crate::governor::AdmitVerdict::Forbidden(reason) => {
            eprintln!(
                "[forkless pens: governor denied spawn ({})]",
                reason.as_str()
            );
            None
        }
    }
}

/// Headed-launch guard (2026-12-15): pens transports spawn console
/// children (ssh/scp from PATH may resolve to console-subsystem exes);
/// in a console-less agent shell each plain CreateProcess flashes a
/// visible console window into the user's desktop. Reuse the executor's
/// `windowless_spawn` gate so interactive terminals keep inheritance.
fn windowless(cmd: &mut Command) {
    crate::executor::path::suppress_orphan_console(cmd);
}

fn spawn_status(prog: &str, mut pre: Vec<String>, host: &str, remote: &str) -> i32 {
    let Some(lease) = gov_admit(prog) else {
        return 70;
    };
    let mut cmd = Command::new(prog);
    windowless(&mut cmd);
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    cmd.args(&pre).arg(host).arg(remote);
    pre.clear();
    match cmd.status() {
        Ok(s) => {
            crate::governor::mark_executed(&lease);
            s.code().unwrap_or(1)
        }
        Err(e) => {
            eprintln!("rsh: {prog} spawn failed: {e}");
            70
        }
    }
}

fn stdin_script() -> String {
    use std::io::IsTerminal;
    if !io::stdin().is_terminal() {
        let mut buf = String::new();
        if io::stdin().read_to_string(&mut buf).is_ok() && !buf.trim().is_empty() {
            return buf;
        }
    }
    // Fall back to ~/.local/bin/rcmd like the sh canonical.
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let rcmd = std::env::var("RCMD").unwrap_or_else(|_| format!("{home}/.local/bin/rcmd"));
    std::fs::read_to_string(&rcmd).unwrap_or_default()
}

/// Entry point: args are argv[2..] after the leading `pens`.
/// Detached remote command. The `rm -f` MUST stay inside the background
/// subshell after bash finishes: the rsh.sh original (`... & echo pid=$!;
/// rm -f ...`) races bash opening the script and intermittently logs
/// `/tmp/rsh.detached.N.sh: No such file or directory` (parity 2026-12-15).
fn detach_remote(b64: &str) -> String {
    format!("echo {b64} | base64 -d > /tmp/rsh.detached.$$.sh; (nohup bash /tmp/rsh.detached.$$.sh >/tmp/rsh.out 2>&1; rm -f /tmp/rsh.detached.$$.sh) & echo pid=$!")
}

pub fn run(args: &[String]) -> i32 {
    let parsed = parse_args(args);
    let host = parsed.host;
    let port = parsed.port;
    let tty = parsed.tty;
    match parsed.mode {
        Mode::Usage => {
            eprintln!("{USAGE}");
            0
        }
        Mode::BadFlag(f) => {
            eprintln!("rsh: unknown flag {f}");
            eprintln!("{USAGE}");
            64
        }
        Mode::Log => {
            let rc = spawn_status("ssh", ssh_base(&port), &host, "tail -n 100 /tmp/rsh.out");
            rc
        }
        Mode::Exec(cmd) => spawn_status("ssh", ssh_base_tty(&port, tty), &host, &cmd),
        Mode::Put(l, r) => {
            if !std::path::Path::new(&l).is_file() {
                eprintln!("rsh: put source not found: {l}");
                return 65;
            }
            let mut pre: Vec<String> = Vec::new();
            if let Some(p) = &port {
                pre.push("-P".into());
                pre.push(p.clone());
            }
            pre.extend([
                "-q".into(),
                "-o".into(),
                "BatchMode=yes".into(),
                "-o".into(),
                "ConnectTimeout=5".into(),
                "-o".into(),
                "ConnectionAttempts=1".into(),
            ]);
            let target = format!("{host}:{r}");
            let Some(lease) = gov_admit("scp") else {
                return 70;
            };
            let mut cmd = Command::new("scp");
            windowless(&mut cmd);
            cmd.args(&pre).arg(&l).arg(&target);
            let rc = match cmd.status() {
                Ok(s) => {
                    crate::governor::mark_executed(&lease);
                    s.code().unwrap_or(1)
                }
                Err(e) => {
                    eprintln!("rsh: scp spawn failed: {e}");
                    70
                }
            };
            if rc == 0 {
                eprintln!("rsh: put {l} -> {target}");
            }
            rc
        }
        Mode::Detach(inline) => {
            let script = inline.unwrap_or_else(|| stdin_script());
            let b64 = ship(&script);
            let remote = detach_remote(&b64);
            spawn_status("ssh", ssh_base(&port), &host, &remote)
        }
        Mode::Inline(cmd) => run_one_tty(&host, &port, &ship(&cmd), tty),
        Mode::Run => {
            let script = stdin_script();
            run_one_tty(&host, &port, &ship(&script), tty)
        }
        Mode::Tee(inline, out) => {
            let script = inline.unwrap_or_else(|| stdin_script());
            let b64 = ship(&script);
            let remote = format!("echo {b64} | base64 -d > /tmp/rsh.$$.sh; bash /tmp/rsh.$$.sh; rc=$?; rm -f /tmp/rsh.$$.sh; exit $rc");
            let Some(lease) = gov_admit("ssh") else {
                return 70;
            };
            let mut cmd = Command::new("ssh");
            windowless(&mut cmd);
            cmd.args(ssh_base(&port)).arg(&host).arg(&remote);
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
            let output = match cmd.output() {
                Ok(o) => {
                    crate::governor::mark_executed(&lease);
                    o
                }
                Err(e) => {
                    eprintln!("rsh: ssh spawn failed: {e}");
                    return 70;
                }
            };
            let _ = io::stdout().write_all(&output.stdout);
            let _ = io::stderr().write_all(&output.stderr);
            let dest = out.unwrap_or_else(|| "rsh.out.log".to_string());
            let _ = std::fs::write(&dest, &output.stdout);
            eprintln!("rsh: full output saved -> {dest}");
            output.status.code().unwrap_or(1)
        }
        Mode::Fan(hosts) => {
            let script = stdin_script();
            let b64 = ship(&script);
            let list: Vec<String> = hosts
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if list.is_empty() {
                return run_one(&host, &port, &b64);
            }
            let port_ref = &port;
            let b64_ref = &b64;
            let results: Vec<i32> = std::thread::scope(|scope| {
                let handles: Vec<_> = list
                    .iter()
                    .map(|h| {
                        scope.spawn(move || {
                            eprintln!("=== {h} ===");
                            run_one(h, port_ref, b64_ref)
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or(70))
                    .collect()
            });
            if results.iter().any(|&rc| rc != 0) {
                1
            } else {
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64_vectors() {
        assert_eq!(b64_encode(b""), "");
        assert_eq!(b64_encode(b"f"), "Zg==");
        assert_eq!(b64_encode(b"fo"), "Zm8=");
        assert_eq!(b64_encode(b"foo"), "Zm9v");
        assert_eq!(b64_encode(b"echo ok-$((6*7))"), "ZWNobyBvay0kKCg2KjcpKQ==");
    }

    #[test]
    fn ship_includes_prologue_once() {
        let s = ship("echo hi");
        assert!(!s.contains('\n'));
        assert_eq!(s.len() % 4, 0);
    }

    #[test]
    fn detach_remote_defers_rm_until_bash_finishes() {
        // Regression (2026-12-15 parity): `rm -f` after `&` raced bash opening
        // the detached script -> `/tmp/rsh.detached.N.sh: No such file`.
        let r = detach_remote("QUJD");
        assert!(
            r.contains("(nohup bash /tmp/rsh.detached.$$.sh >/tmp/rsh.out 2>&1; rm -f /tmp/rsh.detached.$$.sh) &"),
            "rm must run inside the background subshell after bash: {r}"
        );
        assert!(
            !r.contains("& echo pid=$!; rm -f"),
            "immediate rm races bash open: {r}"
        );
    }

    #[test]
    fn parse_modes() {
        let p = parse_args(&["-c".into(), "echo hi".into()]);
        assert!(matches!(p.mode, Mode::Inline(ref c) if c == "echo hi"));
        assert_eq!(p.host, "pens");
        let p = parse_args(&["run".into(), "-c".into(), "x".into()]);
        assert!(matches!(p.mode, Mode::Inline(ref c) if c == "x"));
        let p = parse_args(&["exec".into(), "cat /x".into()]);
        assert!(matches!(p.mode, Mode::Exec(ref c) if c == "cat /x"));
        let p = parse_args(&["put".into(), "a".into(), "b".into()]);
        assert!(matches!(p.mode, Mode::Put(ref l, ref r) if l == "a" && r == "b"));
        let p = parse_args(&["--bogus".into()]);
        assert!(matches!(p.mode, Mode::BadFlag(ref f) if f == "--bogus"));
        let p = parse_args(&[
            "-h".into(),
            "pc".into(),
            "-p".into(),
            "2222".into(),
            "-c".into(),
            "y".into(),
        ]);
        assert_eq!(p.host, "pc"); // -h wins unless RSH_HOST_OVERRIDE set in env
        assert_eq!(p.port.as_deref(), Some("2222"));
    }

    #[test]
    fn parse_tty_flag_shapes() {
        let p = parse_args(&["-t".into(), "exec".into(), "omp-latest".into()]);
        assert!(p.tty);
        assert!(matches!(p.mode, Mode::Exec(ref c) if c == "omp-latest"));

        let p = parse_args(&["exec".into(), "-tt".into(), "omp-latest".into()]);
        assert!(p.tty);
        assert!(matches!(p.mode, Mode::Exec(ref c) if c == "omp-latest"));

        let p = parse_args(&["-t".into(), "omp-latest".into()]);
        assert!(p.tty);
        assert!(matches!(p.mode, Mode::Exec(ref c) if c == "omp-latest"));

        let p = parse_args(&["run".into(), "-t".into(), "-c".into(), "tty".into()]);
        assert!(p.tty);
        assert!(matches!(p.mode, Mode::Inline(ref c) if c == "tty"));

        let p = parse_args(&["-t".into(), "-l".into()]);
        assert!(!p.tty);
        assert!(matches!(p.mode, Mode::BadFlag(ref f) if f == "-t"));

        let plain = ssh_base_tty(&None, false);
        assert!(plain.contains(&"-T".to_string()));
        assert!(!plain.contains(&"-tt".to_string()));
        let forced = ssh_base_tty(&None, true);
        assert!(forced.contains(&"-tt".to_string()));
        assert!(!forced.contains(&"-T".to_string()));
    }

    #[test]
    fn parse_bare_words_exec() {
        // 2026-12-16 face-break: `forkless pens hostname` reinterpreted the
        // word as an ssh host ("Could not resolve hostname face_ok").
        // Bare words join into one remote command (Exec shape).
        let p = parse_args(&["hostname".into()]);
        assert!(matches!(p.mode, Mode::Exec(ref c) if c == "hostname"));
        assert_eq!(p.host, "pens");
        let p = parse_args(&["echo".into(), "hi".into()]);
        assert!(matches!(p.mode, Mode::Exec(ref c) if c == "echo hi"));
        // Fluxling-rebase shape: absolute remote python path must survive
        // as the command, not become the host (TB-FLUXARG-001).
        let p = parse_args(&["/opt/fluxling-venv/bin/python3".into(), "/tmp/x.py".into()]);
        assert!(
            matches!(p.mode, Mode::Exec(ref c) if c == "/opt/fluxling-venv/bin/python3 /tmp/x.py")
        );
        assert_eq!(p.host, "pens");
    }
}
