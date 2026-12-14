//! `userland` builtin — provision the forkless-owned GNU userland.
//!
//! Native replacement for the old install-userland.py script: copies the
//! coreutils set + agent bins + MSYS runtime DLLs from a donor bin dir
//! (default Git for Windows usr/bin) into the userland root. Idempotent
//! (existing files kept); every copied binary is smoke-verified.
//!
//! Usage: userland install [--root DIR] [--donor DIR]
//! Env: FORKLESS_USERLAND_ROOT, FORKLESS_DONOR_BIN.

use std::path::{Path, PathBuf};
use std::process::Command;

const CORE: &[&str] = &[
    "chmod",
    "chgrp",
    "chown",
    "chroot",
    "cmp",
    "dd",
    "dir",
    "dircolors",
    "env",
    "expand",
    "groups",
    "id",
    "kill",
    "link",
    "logname",
    "mkfifo",
    "mknod",
    "nice",
    "numfmt",
    "pathchk",
    "pinky",
    "printenv",
    "readlink",
    "realpath",
    "runcon",
    "shred",
    "sort",
    "stdbuf",
    "stty",
    "sync",
    "test",
    "true",
    "false",
    "unlink",
    "users",
    "vdir",
    "who",
    "whoami",
    "yes",
    "base32",
    "base64",
    "basename",
    "cat",
    "cksum",
    "comm",
    "csplit",
    "cut",
    "date",
    "dirname",
    "du",
    "echo",
    "expr",
    "factor",
    "fold",
    "head",
    "install",
    "join",
    "ln",
    "md5sum",
    "nl",
    "od",
    "paste",
    "pr",
    "ptx",
    "pwd",
    "rm",
    "rmdir",
    "seq",
    "sha1sum",
    "sha224sum",
    "sha256sum",
    "sha384sum",
    "sha512sum",
    "sleep",
    "split",
    "stat",
    "sum",
    "tac",
    "tail",
    "tee",
    "touch",
    "tr",
    "truncate",
    "tsort",
    "uniq",
    "wc",
];

const AGENT: &[&str] = &[
    "diff", "diff3", "patch", "sed", "awk", "gawk", "tar", "gzip", "bzip2", "bunzip2", "bzcat",
    "file", "ldd", "xxd", "jq", "rsync", "iconv", "which", "tty", "hostid", "locale", "less",
    "cygpath", "getconf", "find", "xargs", "mktemp", "df",
];

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

pub fn execute(args: &[String]) -> i32 {
    if args.first().map(|s| s.as_str()) != Some("install") {
        crate::builtins::face_out::err_line(&format!(
            "Usage: userland install [--root DIR] [--donor DIR]"
        ));
        return 125;
    }
    let mut root = PathBuf::from(env_or(
        "FORKLESS_USERLAND_ROOT",
        r"C:\Program Files\coreutils\bin",
    ));
    let mut donor = PathBuf::from(env_or(
        "FORKLESS_DONOR_BIN",
        r"C:\Program Files\Git\usr\bin",
    ));
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                let Some(v) = args.get(i + 1) else {
                    crate::builtins::face_out::err_line(&format!(
                        "userland: --root requires an argument"
                    ));
                    return 125;
                };
                root = PathBuf::from(v);
                i += 2;
            }
            "--donor" => {
                let Some(v) = args.get(i + 1) else {
                    crate::builtins::face_out::err_line(&format!(
                        "userland: --donor requires an argument"
                    ));
                    return 125;
                };
                donor = PathBuf::from(v);
                i += 2;
            }
            other => {
                crate::builtins::face_out::err_line(&format!(
                    "userland: unknown argument '{other}'"
                ));
                return 125;
            }
        }
    }
    if let Err(e) = std::fs::create_dir_all(&root) {
        crate::builtins::face_out::err_line(&format!(
            "userland: cannot create root {}: {e}",
            root.display()
        ));
        return 1;
    }
    // Runtime DLLs first (owned runtime for the copied exes).
    let mut ndll = 0;
    if let Ok(rd) = std::fs::read_dir(&donor) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if name.starts_with("msys-") && name.ends_with(".dll") {
                let dst = root.join(&name);
                if !dst.exists() && std::fs::copy(ent.path(), &dst).is_ok() {
                    ndll += 1;
                }
            }
        }
    }
    {
        let s = format!("DLLs copied: {ndll}");
        crate::builtins::face_out::out_line(&s);
    };
    if !donor.exists() {
        crate::builtins::face_out::err_line(&format!(
            "userland: donor not found: {}",
            donor.display()
        ));
        return 1;
    }
    let mut copied: Vec<&str> = Vec::new();
    let mut present: Vec<&str> = Vec::new();
    let mut absent: Vec<&str> = Vec::new();
    for name in CORE.iter().chain(AGENT.iter()) {
        let src = donor.join(format!("{name}.exe"));
        let dst = root.join(format!("{name}.exe"));
        if !src.exists() {
            absent.push(name);
        } else if dst.exists() {
            present.push(name);
        } else if std::fs::copy(&src, &dst).is_ok() {
            copied.push(name);
        } else {
            absent.push(name);
        }
    }
    println!(
        "copied: {}",
        if copied.is_empty() {
            "(none — nothing newly installed)".into()
        } else {
            copied.join(" ")
        }
    );
    {
        let s = format!("already present: {} ({})", present.len(), present.join(" "));
        crate::builtins::face_out::out_line(&s);
    };
    println!(
        "not in donor: {}",
        if absent.is_empty() {
            "(none)".into()
        } else {
            absent.join(" ")
        }
    );
    if copied.is_empty() && present.is_empty() {
        eprintln!(
            "userland: NOTHING installed and nothing present — donor {} yielded zero binaries",
            donor.display()
        );
        return 1;
    }
    // Smoke-verify ALL present binaries (kept copies included), not only
    // newly copied: a stale/corrupt kept copy must fail loudly here.
    let mut bad = 0;
    for name in copied.iter().chain(present.iter()) {
        let exe = root.join(format!("{name}.exe"));
        // Governor admission (funnel completion): smoke probes
        // lease like any spawn; deny counts as smoke failure.
        let gov_lease = match crate::governor::admit_verdict(
            crate::governor::SpawnKind::External,
            &exe.to_string_lossy(),
            &crate::governor::current_lineage(),
        ) {
            crate::governor::AdmitVerdict::Ready(lease) => Some(lease),
            crate::governor::AdmitVerdict::Waiting {
                kind,
                retry_after_ms,
                obligation,
            } => {
                crate::builtins::face_out::err_line(&format!(
                    "userland: governor waiting for {name} ({kind}, retry_after_ms={retry_after_ms}, obligation={obligation})"
                ));
                None
            }
            crate::governor::AdmitVerdict::Forbidden(reason) => {
                crate::builtins::face_out::err_line(&format!(
                    "userland: governor denied smoke spawn for {name} ({})",
                    reason.as_str()
                ));
                None
            }
        };
        let ok = match &gov_lease {
            Some(lease) => {
                let result = Command::new(&exe)
                    .arg("--version")
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .env(crate::governor::GOV_TOKEN_ENV, lease.token())
                    .status();
                if result.is_ok() {
                    crate::governor::mark_executed(lease);
                }
                result.map(|s| s.success()).unwrap_or(false)
            }
            None => false,
        };
        if !ok {
            bad += 1;
            crate::builtins::face_out::err_line(&format!("userland: smoke FAILED for {name}"));
        }
    }
    let _ = Path::new("");
    println!(
        "smoke failures: {bad} (verified {} present+copied)",
        copied.len() + present.len()
    );
    if bad > 0 || !absent.is_empty() {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_errors() {
        assert_eq!(execute(&[]), 125);
        assert_eq!(execute(&["bogus".into()]), 125);
    }

    #[test]
    fn lists_cover_coreutils() {
        assert!(CORE.contains(&"sort"));
        assert!(AGENT.contains(&"diff"));
    }
}
