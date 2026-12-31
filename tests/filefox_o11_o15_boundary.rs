//! filefox lane O11-O15 — Win32 filesystem-boundary oddities, probed
//! 2026-12-13 (artifacts: target/issue-suites/results/filefox-20261213/).
//!
//! Internal names stay byte-exact; the boundary translations happen ONCE
//! at open/rename/stat calls:
//! - O11 reserved device names are devices, never files: touch/mkdir/cp
//!   must not create CON/AUX/COM1/... files (echo > NUL passthrough locks).
//! - O12 trailing dot/space is literal: Win32 strips it in non-verbatim
//!   paths, so boundary opens use the `\\?\` verbatim form.
//! - O13 case-only rename works (mv); cp onto itself — including the
//!   case-variant spelling, the same file on a case-insensitive volume —
//!   is the GNU same-file error (coreutils copy.c; GNU bash
//!   general.c:673 same_file dev+ino identity), never a truncate.
//! - O14 locked replace: honest busy diagnostic, no loop (locked-image
//!   shape probed live in the lane driver; the copy-onto-running lock
//!   below uses a held copy of the shell binary itself).
//! - O15 timestamps: test.c:330 filecomp (:349-351) missing-file cells
//!   and same-stamp equality lock (WSL GNU oracle 2026-12-13 agreed).
//!
//! Windows-only: reserved names and trailing-dot stripping are DOS
//! boundary facts; on unix these names are ordinary files.

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn shell_bin() -> PathBuf {
    if let Some(path) = option_env!("CARGO_BIN_EXE_ionone") {
        return PathBuf::from(path);
    }
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(profile)
        .join(if cfg!(windows) {
            "forkless.exe"
        } else {
            "forkless"
        })
}

struct Output {
    status: i32,
    stdout: String,
    stderr: String,
}

fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "filefox-o11o15-{tag}-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn run_in(dir: &std::path::Path, script: &str) -> Output {
    let mut child = Command::new(shell_bin())
        .args(["-c", script])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forkless");
    let _ = child.stdin.take();
    let output = child.wait_with_output().expect("wait forkless");
    Output {
        status: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).replace('\r', ""),
    }
}

fn listing(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("listdir")
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
        .collect();
    names.sort();
    names
}

#[cfg(windows)]
#[test]
fn o11_touch_reserved_never_creates_file() {
    for name in ["CON", "AUX", "COM1", "LPT1", "PRN", "NUL", "con"] {
        let dir = fresh_dir(&format!("touch-{name}"));
        let out = run_in(&dir, &format!("touch {name}; echo rc=$?"));
        assert!(
            out.stdout.contains("rc=1"),
            "touch {name}: expected rc=1, got status={} stdout={:?} stderr={:?}",
            out.status,
            out.stdout,
            out.stderr
        );
        assert!(
            out.stderr.contains(&format!("cannot touch '{name}'")),
            "touch {name}: stderr={:?}",
            out.stderr
        );
        assert!(
            !listing(&dir).iter().any(|n| n.eq_ignore_ascii_case(name)),
            "touch {name} created a file: {:?}",
            listing(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(windows)]
#[test]
fn o11_mkdir_and_cp_reserved_never_create() {
    let dir = fresh_dir("mkdir-con");
    let out = run_in(&dir, "mkdir CON; echo rc=$?");
    assert!(
        out.stdout.contains("rc=1"),
        "mkdir CON stdout={:?}",
        out.stdout
    );
    assert!(
        listing(&dir).is_empty(),
        "mkdir CON created: {:?}",
        listing(&dir)
    );
    let _ = std::fs::remove_dir_all(&dir);

    let dir = fresh_dir("cp-to-con");
    let out = run_in(&dir, "printf DATA > src1; cp src1 CON; echo rc=$?");
    assert!(
        out.stdout.contains("rc=1"),
        "cp to CON stdout={:?} err={:?}",
        out.stdout,
        out.stderr
    );
    assert!(
        !listing(&dir).iter().any(|n| n.eq_ignore_ascii_case("CON")),
        "cp created CON file: {:?}",
        listing(&dir)
    );
    let _ = std::fs::remove_dir_all(&dir);

    let dir = fresh_dir("cp-from-con");
    let out = run_in(&dir, "cp CON dst1; echo rc=$?");
    assert!(
        out.stdout.contains("rc=1"),
        "cp from CON stdout={:?} err={:?}",
        out.stdout,
        out.stderr
    );
    assert!(
        !listing(&dir).contains(&"dst1".to_string()),
        "cp from CON created dst: {:?}",
        listing(&dir)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn o11_device_passthrough_and_test_locks() {
    let dir = fresh_dir("passthrough");
    // echo > NUL: device passthrough, rc 0, no file (locked pre-fix shape).
    let out = run_in(&dir, "echo hi > NUL; echo rc=$?");
    assert!(
        out.stdout.contains("rc=0"),
        "echo>NUL stdout={:?} err={:?}",
        out.stdout,
        out.stderr
    );
    assert!(
        listing(&dir).is_empty(),
        "echo>NUL created: {:?}",
        listing(&dir)
    );
    // cp to /dev/null-from-NUL direction: cp NUL dst is an empty file, rc 0.
    let out = run_in(&dir, "cp NUL dst1; echo rc=$?");
    assert!(
        out.stdout.contains("rc=0"),
        "cp-from-NUL stdout={:?} err={:?}",
        out.stdout,
        out.stderr
    );
    assert_eq!(std::fs::read(dir.join("dst1")).unwrap_or_default(), b"");
    // test: device exists (-e) but is not a regular file/dir (-f/-d);
    // ./NUL must agree with NUL (dot-slash divergence was the red).
    for (script, expect) in [
        ("test -e NUL; echo rc=$?", "rc=0"),
        ("test -e ./NUL; echo rc=$?", "rc=0"),
        ("test -e CON; echo rc=$?", "rc=0"),
        ("test -f NUL; echo rc=$?", "rc=1"),
        ("test -d NUL; echo rc=$?", "rc=1"),
        ("test -f CON; echo rc=$?", "rc=1"),
        ("test -c NUL; echo rc=$?", "rc=0"),
    ] {
        let out = run_in(&dir, script);
        assert!(
            out.stdout.contains(expect),
            "{script}: expected {expect}, got stdout={:?} err={:?}",
            out.stdout,
            out.stderr
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn o12_trailing_dot_space_literal_at_boundary() {
    let dir = fresh_dir("trailing");
    // Owned-boundary creates: touch/mkdir iterate CpNode eff_paths and
    // cp lands through the same nodes. Redirect `> 'rd.'` creation and
    // cat readback cross the path.rs funnel (pathfox lane) — those
    // shapes are pinned in the lane matrix + patch artifact, not here.
    let out = run_in(&dir, "touch 'td.'; touch 'ts '; mkdir 'md.'; printf X > plainX; cp plainX 'rd.'; printf Y > plainY; cp plainY 'rs '");
    assert_eq!(out.status, 0, "setup err={:?}", out.stderr);
    let names = listing(&dir);
    assert!(
        names.contains(&"td.".to_string()),
        "touch dot listing={names:?}"
    );
    assert!(
        names.contains(&"ts ".to_string()),
        "touch space listing={names:?}"
    );
    assert!(
        names.contains(&"md.".to_string()),
        "mkdir dot listing={names:?}"
    );
    assert!(
        names.contains(&"rd.".to_string()),
        "cp dot listing={names:?}"
    );
    assert!(
        names.contains(&"rs ".to_string()),
        "cp space listing={names:?}"
    );
    // Byte-exact identity: the stripped twin is a different (missing) name.
    let out = run_in(&dir, "test -f 'rd.'; echo dotrc=$?; test -f rd; echo plainrc=$?; test -f 'rs '; echo sprc=$?; test -d 'md.'; echo drc=$?; test -d md; echo dplain=$?");
    assert!(
        out.stdout.contains("dotrc=0"),
        "test dot stdout={:?}",
        out.stdout
    );
    assert!(
        out.stdout.contains("plainrc=1"),
        "test plain-twin stdout={:?}",
        out.stdout
    );
    assert!(
        out.stdout.contains("sprc=0"),
        "test space stdout={:?}",
        out.stdout
    );
    assert!(
        out.stdout.contains("drc=0"),
        "test dir dot stdout={:?}",
        out.stdout
    );
    assert!(
        out.stdout.contains("dplain=1"),
        "test dir plain stdout={:?}",
        out.stdout
    );
    // cp destination keeps the literal trailing dot.
    let out = run_in(&dir, "printf CP > plain1; cp plain1 'cdest.'; echo rc=$?");
    assert!(
        out.stdout.contains("rc=0"),
        "cp dot stdout={:?} err={:?}",
        out.stdout,
        out.stderr
    );
    assert!(
        listing(&dir).contains(&"cdest.".to_string()),
        "cp listing={:?}",
        listing(&dir)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn o13_case_rename_locks_and_cp_same_file() {
    let dir = fresh_dir("case-rename");
    let out = run_in(&dir, "touch FooCase; mv FooCase foocase; echo rc=$?");
    assert!(
        out.stdout.contains("rc=0"),
        "mv file case stdout={:?} err={:?}",
        out.stdout,
        out.stderr
    );
    assert_eq!(listing(&dir), vec!["foocase".to_string()]);
    let out = run_in(&dir, "mkdir DirCase; mv DirCase dircase; echo rc=$?");
    assert!(
        out.stdout.contains("rc=0"),
        "mv dir case stdout={:?} err={:?}",
        out.stdout,
        out.stderr
    );
    assert!(
        listing(&dir).contains(&"dircase".to_string()),
        "dir listing={:?}",
        listing(&dir)
    );
    let _ = std::fs::remove_dir_all(&dir);

    for (tag, setup) in [
        ("cp-same", "printf SAME > f1; cp f1 f1; echo rc=$?"),
        ("cp-case", "printf SAME > SrcC; cp SrcC srcc; echo rc=$?"),
    ] {
        let dir = fresh_dir(tag);
        let out = run_in(&dir, setup);
        assert!(
            out.stdout.contains("rc=1"),
            "{tag} stdout={:?} err={:?}",
            out.stdout,
            out.stderr
        );
        assert!(
            out.stderr.contains("are the same file"),
            "{tag}: expected GNU same-file diag, err={:?}",
            out.stderr
        );
        // Content intact, no second file materialised under another case.
        let names = listing(&dir);
        assert_eq!(names.len(), 1, "{tag} listing={names:?}");
        let body = std::fs::read(dir.join(&names[0])).unwrap_or_default();
        assert_eq!(body, b"SAME", "{tag} content mutated");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(windows)]
#[test]
fn o15_timestamp_comparison_locks() {
    let dir = fresh_dir("timestamps");
    let out = run_in(
        &dir,
        "touch -d @1700000000 tC; touch -d @1700000000 tD; \
         test tC -nt tD; echo cntd=$?; test tC -ot tD; echo cotd=$?; \
         touch -d @1700000002 tE; test tE -nt tC; echo entc=$?; test tC -nt tE; echo cntE=$?",
    );
    for expect in ["cntd=1", "cotd=1", "entc=0", "cntE=1"] {
        assert!(
            out.stdout.contains(expect),
            "same-stamp: expected {expect} in {:?}",
            out.stdout
        );
    }
    // Missing-file cells (test.c:349-350 filecomp): match the GNU oracle.
    let out = run_in(
        &dir,
        ": > real15; test missing15 -nt real15; echo a=$?; test real15 -nt missing15; echo b=$?; \
         test missing15 -ot real15; echo c=$?; test real15 -ot missing15; echo d=$?; \
         test missingA -nt missingB; echo e=$?; test missingA -ot missingB; echo f=$?",
    );
    for expect in ["a=1", "b=0", "c=0", "d=1", "e=1", "f=1"] {
        assert!(
            out.stdout.contains(expect),
            "missing cells: expected {expect} in {:?}",
            out.stdout
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn o14_cp_onto_running_image_busy_then_force_replaces() {
    let dir = fresh_dir("locked");
    let locked = dir.join("forkless-locked.exe");
    std::fs::copy(shell_bin(), &locked).expect("copy shell image");
    let holder_script = dir.join("holder.sh");
    std::fs::write(&holder_script, "sleep 30\n").expect("holder script");
    std::fs::write(dir.join("repl.bin"), b"NEWIMAGE").expect("replacement");
    let mut holder = Command::new(&locked)
        .arg(&holder_script)
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn holder");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let alive = holder.try_wait().expect("poll holder").is_none();
    let size_before = std::fs::metadata(&locked).map(|m| m.len()).unwrap_or(0);
    let plain = run_in(&dir, "cp repl.bin forkless-locked.exe; echo rc=$?");
    let size_mid = std::fs::metadata(&locked).map(|m| m.len()).unwrap_or(0);
    let forced = run_in(&dir, "cp -f repl.bin forkless-locked.exe; echo rc=$?");
    let size_after = std::fs::metadata(&locked).map(|m| m.len()).unwrap_or(0);
    let _ = holder.kill();
    let _ = holder.wait();
    assert!(alive, "holder exited before attacks (image not locked)");
    assert!(
        plain.stdout.contains("rc=1") && plain.stderr.contains("Device or resource busy"),
        "cp onto running: stdout={:?} err={:?}",
        plain.stdout,
        plain.stderr
    );
    assert_eq!(
        size_mid, size_before,
        "plain cp onto running image mutated it"
    );
    assert!(
        forced.stdout.contains("rc=0"),
        "cp -f onto running: stdout={:?} err={:?}",
        forced.stdout,
        forced.stderr
    );
    assert_eq!(
        size_after, 8,
        "cp -f must replace-by-unlink leaving the new bytes"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
