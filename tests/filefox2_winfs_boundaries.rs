//! filefox2 NW6 — Win32 filesystem boundary oddities O11–O15.
//!
//! Invariant under test: internal names stay byte-exact; the Win32
//! boundary facts (DOS device names, trailing dot/space stripping,
//! case-insensitive identity, sharing-violation replace refusal,
//! timestamp granularity) are translated ONCE at open/rename/stat.
//!
//! Oracles: GNU bash redir.c:237 do_redirections / redir.c:725
//! redir_open own the redirect opens; builtins/test.c `-nt`/`-ot`
//! compare full stat mtimes; cp/mv/stat/find/touch are GNU coreutils
//! (emulated faces here, external binaries for mv/install/stat/find).
//! Probes (2026-12-13, target/debug/forkless.exe): `echo >NUL` rc0
//! no file (lock), `mv Foo foo` rc0 stored case changes (lock).

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        // Best-effort: a still-locked aside from the O14 running-image
        // case belongs to a dead process by drop time and removes.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(case: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!(
        "filefox2-{case}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch");
    // Deliberately NOT canonicalized: canonicalize mints a `\\?\`
    // cwd spelling, which would mask the plain-path boundary faces
    // under test (the redirect create must escape verbatim itself).
    Scratch(dir)
}

fn run_script(dir: &Path, script: &str) -> (String, String, Option<i32>) {
    let script_path = dir.join("case.sh");
    std::fs::write(&script_path, script).expect("write case.sh");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ionone"));
    cmd.arg(&script_path)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn forkless");
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        match child.try_wait().expect("poll forkless") {
            Some(status) => break status,
            None => {
                assert!(Instant::now() < deadline, "forkless timed out: {script}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    };
    let output = child.wait_with_output().expect("collect output");
    assert_eq!(output.status.code(), status.code());
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        status.code(),
    )
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("read scratch dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "case.sh")
        .collect();
    names.sort();
    names
}

/// Create a file whose literal name Win32 would otherwise never
/// store (trailing dot/space, reserved device stem) via the
/// extended-length `\\?\` prefix — the host-side fixture for names
/// the shell must then judge at its boundary.
fn verbatim_write(path: &Path, bytes: &[u8]) {
    let text = path.to_string_lossy().into_owned();
    // Tolerate an already-verbatim spelling (canonicalized parents).
    let rest = text
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\?\UNC\{rest}"))
        .unwrap_or_else(|| text.strip_prefix(r"\\?\").unwrap_or(&text).to_string());
    let verbatim = if rest.starts_with(r"\\?\") {
        rest
    } else {
        format!(r"\\?\{rest}")
    };
    std::fs::write(Path::new(&verbatim), bytes).expect("verbatim write");
}

#[test]
fn o11_output_redirects_never_create_literal_device_files() {
    let dir = scratch("o11-redir");
    let (stdout, stderr, _code) = run_script(
        &dir.0,
        "echo hi > CON\n\
         echo rc-con=$?\n\
         echo hi > AUX\n\
         echo rc-aux=$?\n\
         echo hi > NUL\n\
         echo rc-nul=$?\n\
         echo hi > ./NUL\n\
         echo rc-dotnul=$?\n\
         echo hi >> CON\n\
         echo rc-appendcon=$?\n",
    );
    assert!(
        stdout.contains("rc-con=0"),
        "stdout {stdout:?} stderr {stderr:?}"
    );
    assert!(
        stdout.contains("rc-nul=0"),
        "stdout {stdout:?} stderr {stderr:?}"
    );
    assert!(
        stdout.contains("rc-dotnul=0"),
        "stdout {stdout:?} stderr {stderr:?}"
    );
    assert_eq!(
        entries(&dir.0),
        Vec::<String>::new(),
        "no literal CON/AUX/NUL file may land in the cwd"
    );
}

#[test]
fn o11_cat_never_reads_literal_device_file() {
    let dir = scratch("o11-catlit");
    // A literal CON file exists on disk (placed via \\?\): the shell
    // name CON still denotes the device, so cat must refuse, never
    // serve the file bytes.
    verbatim_write(&dir.0.join("CON"), b"HOSTLIT\n");
    let (stdout, _stderr, _code) = run_script(
        &dir.0,
        "cat CON\necho cat-con-rc=$?\ncat NUL\necho cat-nul-rc=$?\n",
    );
    assert!(stdout.contains("cat-con-rc=1"), "stdout {stdout:?}");
    assert!(stdout.contains("cat-nul-rc=0"), "stdout {stdout:?}");
    assert!(
        !stdout.contains("HOSTLIT"),
        "device read as file: {stdout:?}"
    );
}

#[test]
fn o11_test_device_truth_lock() {
    let dir = scratch("o11-test");
    let (stdout, _stderr, _code) = run_script(
        &dir.0,
        "test -e NUL && echo e-nul-YES || echo e-nul-NO\n\
         test -c NUL && echo c-nul-YES || echo c-nul-NO\n\
         test -f NUL && echo f-nul-YES || echo f-nul-NO\n\
         test -e CON && echo e-con-YES || echo e-con-NO\n\
         test -c CON && echo c-con-YES || echo c-con-NO\n\
         test -e ./NUL && echo e-dotnul-YES || echo e-dotnul-NO\n",
    );
    assert!(stdout.contains("e-nul-YES"), "{stdout:?}");
    assert!(stdout.contains("c-nul-YES"), "{stdout:?}");
    assert!(stdout.contains("f-nul-NO"), "{stdout:?}");
    assert!(stdout.contains("e-con-YES"), "{stdout:?}");
    assert!(stdout.contains("c-con-YES"), "{stdout:?}");
    assert!(stdout.contains("e-dotnul-YES"), "{stdout:?}");
}

#[test]
fn o12_redirect_create_append_trailing_literal() {
    let dir = scratch("o12-create");
    let (stdout, stderr, code) = run_script(
        &dir.0,
        "echo x > 'vdot.'\n\
         echo y >> 'vdot.'\n\
         echo z > 'sp '\n\
         cat 'vdot.'\n\
         cat 'sp '\n",
    );
    assert_eq!(code, Some(0), "stdout {stdout:?} stderr {stderr:?}");
    assert!(stdout.contains("x\ny\n"), "{stdout:?}");
    assert!(stdout.contains("z\n"), "{stdout:?}");
    assert_eq!(
        entries(&dir.0),
        vec!["sp ".to_string(), "vdot.".to_string()],
        "trailing dot/space names must survive literally"
    );
}

#[test]
fn o12_input_faces_read_literal_trailing() {
    let dir = scratch("o12-input");
    verbatim_write(&dir.0.join("lit."), b"DOTLIT\n");
    let (stdout, stderr, _code) = run_script(
        &dir.0,
        "cat 'lit.'\n\
         echo cat-rc=$?\n\
         cat < 'lit.'\n\
         echo redir-rc=$?\n\
         test -f 'lit.' && echo tf-dot-YES || echo tf-dot-NO\n\
         test -f lit && echo tf-plain-YES || echo tf-plain-NO\n",
    );
    assert_eq!(
        stdout.matches("DOTLIT").count(),
        2,
        "both cat faces read the literal file: {stdout:?} stderr {stderr:?}"
    );
    assert!(stdout.contains("cat-rc=0"), "{stdout:?}");
    assert!(stdout.contains("redir-rc=0"), "{stdout:?}");
    assert!(stdout.contains("tf-dot-YES"), "{stdout:?}");
    assert!(stdout.contains("tf-plain-NO"), "{stdout:?}");
}

#[test]
fn o13_case_only_rename_file_and_dir_lock() {
    let dir = scratch("o13-rename");
    let (stdout, stderr, _code) = run_script(
        &dir.0,
        "echo content > Foo\n\
         mv Foo foo\n\
         echo mv-file=$?\n\
         mkdir DirA\n\
         echo x > DirA/inner\n\
         mv DirA dira\n\
         echo mv-dir=$?\n\
         mv foo FOO\n\
         mv dira DIRA\n",
    );
    assert!(stdout.contains("mv-file=0"), "{stdout:?} {stderr:?}");
    assert!(stdout.contains("mv-dir=0"), "{stdout:?} {stderr:?}");
    assert_eq!(
        entries(&dir.0),
        vec!["DIRA".to_string(), "FOO".to_string()],
        "stored case must change with the rename"
    );
    assert_eq!(
        std::fs::read(dir.0.join("DIRA").join("inner")).expect("inner"),
        b"x\n"
    );
    assert_eq!(std::fs::read(dir.0.join("FOO")).expect("FOO"), b"content\n");
}

#[test]
fn o13_cp_same_file_case_variant_lock() {
    let dir = scratch("o13-cpsame");
    std::fs::write(dir.0.join("FOO"), b"content\n").expect("seed FOO");
    let (stdout, _stderr, _code) = run_script(
        &dir.0,
        "cp FOO foo\necho cp-rc=$?\ncp -f FOO foo\necho cpf-rc=$?\n",
    );
    assert!(stdout.contains("cp-rc=1"), "{stdout:?}");
    assert!(stdout.contains("cpf-rc=1"), "{stdout:?}");
    assert_eq!(
        std::fs::read(dir.0.join("FOO")).expect("FOO intact"),
        b"content\n",
        "cp -f must never unlink/truncate its own source"
    );
}

#[test]
fn o14_cp_locked_running_image_rename_aside() {
    let dir = scratch("o14-running");
    // A running copy of the shell binary: its image is locked
    // against overwrite/truncate but renamable (the classic
    // locked-image replace shape).
    let locked = dir.0.join("locked.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_ionone"), &locked).expect("copy locked image");
    let sleeper = dir.0.join("sleeper.sh");
    std::fs::write(&sleeper, "echo ready\nread line\necho got:$line\n").expect("sleeper");
    let mut child = Command::new(&locked)
        .arg(&sleeper)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn locked sleeper");
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().expect("poll sleeper").is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        child.try_wait().expect("poll sleeper").is_none(),
        "sleeper must be running"
    );

    let (stdout, stderr, _code) = run_script(
        &dir.0,
        "echo NEWBYTES > new.bin\ncp new.bin locked.exe\necho cp-rc=$?\n",
    );
    assert!(
        stdout.contains("cp-rc=0"),
        "cp onto a running image lands via rename-aside+retry: {stdout:?} {stderr:?}"
    );
    assert_eq!(
        std::fs::read(&locked).expect("locked.exe path after cp"),
        b"NEWBYTES\n"
    );
    assert!(
        child.try_wait().expect("poll sleeper").is_none(),
        "rename-aside must not disturb the running image"
    );
    // Release the sleeper and reap it (bounded).
    {
        use std::io::Write;
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = stdin.write_all(b"hello\n");
            let _ = stdin.flush();
        }
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().expect("poll sleeper").is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn o14_cp_share_locked_dest_honest_busy_lock() {
    let dir = scratch("o14-sharelocked");
    let dest = dir.0.join("locked2.bin");
    std::fs::write(&dest, b"OLD2\n").expect("seed dest");
    // Hold the dest open share-read-only (deny write): rename-aside
    // is impossible, so cp must refuse honestly with the busy
    // diagnostic and leave the bytes untouched.
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const std::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: *const std::ffi::c_void,
        ) -> *const std::ffi::c_void;
        fn CloseHandle(handle: *const std::ffi::c_void) -> i32;
    }
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = dest.as_os_str().encode_wide().collect();
    wide.push(0);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0x8000_0000, // GENERIC_READ
            1,           // FILE_SHARE_READ (deny write/delete)
            std::ptr::null(),
            3,    // OPEN_EXISTING
            0x80, // FILE_ATTRIBUTE_NORMAL
            std::ptr::null(),
        )
    };
    assert!(
        !handle.is_null() && handle as isize != -1,
        "deny-write handle must open"
    );
    let (stdout, stderr, _code) = run_script(
        &dir.0,
        "echo NEW2 > new2.bin\ncp new2.bin locked2.bin\necho cp-rc=$?\n",
    );
    unsafe {
        CloseHandle(handle);
    }
    assert!(stdout.contains("cp-rc=1"), "{stdout:?} {stderr:?}");
    assert!(
        stderr.contains("Device or resource busy"),
        "honest busy diagnostic required: {stderr:?}"
    );
    assert_eq!(
        std::fs::read(&dest).expect("dest intact"),
        b"OLD2\n",
        "a refused locked replace leaves the dest bytes untouched"
    );
}

#[test]
fn o15_test_and_find_timestamps_lock() {
    let dir = scratch("o15-times");
    let (stdout, stderr, code) = run_script(
        &dir.0,
        "touch -d '2020-01-01 00:00:00' told\n\
         touch -d '2020-01-01 00:00:01' tnew\n\
         touch -d '2020-01-01 00:00:00' tsame\n\
         test tnew -nt told && echo tnew-nt-told-YES || echo tnew-nt-told-NO\n\
         test told -ot tnew && echo told-ot-tnew-YES || echo told-ot-tnew-NO\n\
         test told -nt tsame && echo told-nt-tsame-YES || echo told-nt-tsame-NO\n\
         test told -ot tsame && echo told-ot-tsame-YES || echo told-ot-tsame-NO\n\
         find . -newer told -print\n",
    );
    assert_eq!(code, Some(0), "{stdout:?} {stderr:?}");
    assert!(stdout.contains("tnew-nt-told-YES"), "{stdout:?}");
    assert!(stdout.contains("told-ot-tnew-YES"), "{stdout:?}");
    assert!(stdout.contains("told-nt-tsame-NO"), "{stdout:?}");
    assert!(stdout.contains("told-ot-tsame-NO"), "{stdout:?}");
    assert!(stdout.contains("./tnew"), "find -newer: {stdout:?}");
    assert!(
        !stdout.contains("./tsame"),
        "find -newer must exclude same-tick: {stdout:?}"
    );
}
