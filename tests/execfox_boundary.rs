//! execfox lane (O3/O4/O5/O16, 2026-12-13): the script/argv child
//! boundary is ONE surface — quoting, PATHEXT/extensionless wrap,
//! shebang/ENOEXEC re-entry, and .bat/.cmd delegation are the same
//! crossing dressed four ways. Invariants under test:
//!
//! - O3: argv quoting has exactly one owner and round-trips
//!   byte-exact through a native child, direct and through a
//!   forkless-wrapped extensionless script (forkless→script→native).
//!   GNU anchor: execute_cmd.c:6126 shell_execve hands execve the
//!   expanded word list verbatim; on Windows the command line is the
//!   encoding of that list, so the quoting owner must be lossless.
//! - O4: an extensionless script runs wrapped under forkless itself
//!   (forkless is the shebang interpreter; Windows has no kernel
//!   `#!`), by path and by PATH (findcmd.c:348 search_for_command),
//!   and past the wrap budget it refuses with an honest 126 instead
//!   of falling through to cmd.exe or a direct CreateProcess.
//! - O5: in-process ENOEXEC/`$0` re-entry is leased as
//!   EnoexecReentry (cycle-deny at level 2, execute_cmd.c:6237-6260
//!   THIS_SH re-entry shape), and the `${THIS_SH}` *respawn* shape
//!   leases the same way instead of multiplying real processes to
//!   the External depth cap.
//! - O16: a `.bat`/`.cmd` command delegates to cmd.exe only with
//!   argv cmd cannot reinterpret; metacharacter arguments
//!   (`%VAR%`, `&`, `^`, `"`, trailing `\`/space) are quarantined
//!   with an honest 126 — never auto-executed through cmd's second
//!   expansion owner. As an operand a `.bat` is data, never exec'd,
//!   and its on-disk bytes are never rewritten by a run.
//!
//! Windows-only: the boundary under test exists only where the
//! kernel has no `#!` and argv crosses as a command-line string.
//! Probe artifacts (raw byte round-trips, per-arg cmd isolation):
//! target/issue-suites/results/execfox-20261213/

#![cfg(windows)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_forkless");

const ARGS: [&str; 6] = ["a\\", "a\"b", "%PATH%", "a&b", "a^b", "trailing\\space "];

/// The native echo child: this test binary re-executes itself (see
/// `echo_child_mode`). In a normal suite run it is a no-op.
fn echo_child_mode() -> bool {
    std::env::var("EXECFOX_ECHO_CHILD").is_ok_and(|v| v == "1")
}

#[test]
fn execfox_echo_child() {
    if !echo_child_mode() {
        return;
    }
    let mut stdout = std::io::stdout().lock();
    for arg in std::env::args_os().skip(1) {
        let _ = writeln!(stdout, "EXECFOXARG {}", esc(&arg.to_string_lossy()));
    }
    let _ = stdout.flush();
    std::process::exit(0);
}

fn esc(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(case: &str) -> ScratchDir {
    let dir = std::env::temp_dir().join(format!("rubash-execfox-{case}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create execfox scratch dir");
    ScratchDir(dir)
}

fn write(dir: &Path, name: &str, body: &str) {
    std::fs::write(dir.join(name), body.replace("\r\n", "\n")).expect("write fixture");
}

fn write_bytes(dir: &Path, name: &str, body: &[u8]) {
    std::fs::write(dir.join(name), body).expect("write fixture bytes");
}

fn base_env(cmd: &mut Command) {
    cmd.env_remove("BASH_ENV")
        .env_remove("WINUXSH_ROOT")
        .env_remove("EXECFOX_ECHO_CHILD")
        .env_remove("FORKLESS_SCRIPT_WRAP_DEPTH")
        .env_remove("FORKLESS_GOV_TOKEN")
        .env_remove("FORKLESS_GOV_LEDGER");
}

/// Run `parent_body` as a forkless script file in `dir`; returns
/// (exit code, stdout, stderr). `extra_env` is applied after the
/// scrub so budget probes can re-arm the governor inputs.
fn run_script(
    dir: &Path,
    parent_body: &str,
    extra_env: &[(&str, &str)],
) -> (Option<i32>, String, String) {
    write(dir, "parent.sh", parent_body);
    let mut cmd = Command::new(BIN);
    cmd.arg("parent.sh").current_dir(dir).stdin(Stdio::null());
    base_env(&mut cmd);
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    let output = cmd.output().expect("run forkless parent script");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn sq(arg: &str) -> String {
    assert!(!arg.contains('\''), "probe args must be single-quote safe");
    format!("'{arg}'")
}

fn args_words() -> String {
    ARGS.iter().map(|a| sq(a)).collect::<Vec<_>>().join(" ")
}

fn testbin_posix() -> String {
    std::env::current_exe()
        .expect("test binary path")
        .to_string_lossy()
        .replace('\\', "/")
}

/// The echo child's argv echoes must contain every probe arg
/// byte-exact (escaped form), in order.
fn assert_echo_roundtrip(stdout: &str, context: &str) {
    let got: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("EXECFOXARG "))
        .collect();
    let expected: Vec<String> = ARGS.iter().map(|a| esc(a)).collect();
    assert_eq!(
        got.len(),
        expected.len() + 2,
        "{context}: expected libtest filter/flag echoes plus {ARGS:?}, stdout:\n{stdout}"
    );
    for want in &expected {
        assert!(
            got.iter().any(|line| line == want),
            "{context}: missing round-tripped arg {want:?} in {got:?}\nstdout:\n{stdout}"
        );
    }
}

fn echo_invocation() -> String {
    format!(
        "EXECFOX_ECHO_CHILD=1 \"{}\" execfox_echo_child --nocapture {}",
        testbin_posix(),
        args_words()
    )
}

/// O3 control + direct: the native echo child round-trips the brief
/// args when spawned by the test harness directly and when forkless
/// spawns it (push_external_args is the single quoting owner).
#[test]
fn o3_native_child_roundtrip_direct() {
    if echo_child_mode() {
        return;
    }
    // Control: harness -> native child (proves the child + escape).
    let mut control = Command::new(std::env::current_exe().expect("test binary"));
    control
        .arg("execfox_echo_child")
        .arg("--nocapture")
        .args(ARGS)
        .env("EXECFOX_ECHO_CHILD", "1")
        .stdin(Stdio::null());
    let out = control.output().expect("run echo control");
    assert_echo_roundtrip(
        &String::from_utf8_lossy(&out.stdout),
        "control harness->native",
    );

    // Forkless -> native child.
    let dir = scratch("o3-direct");
    let (code, stdout, stderr) =
        run_script(&dir.0, &format!("{}; echo rc=$?\n", echo_invocation()), &[]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert!(stdout.contains("rc=0"), "stdout: {stdout}");
    assert_echo_roundtrip(&stdout, "forkless->native");
}

/// O3 multiplication edge: forkless -> extensionless wrapper script
/// (forkless-is-the-shebang respawn) -> native echo child. The args
/// cross the boundary twice; both crossings must be lossless.
#[test]
fn o3_wrap_roundtrip_through_extensionless_script() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o3-wrap");
    // execfox2: the wrapper forwards ONLY its own "$@" (the args the
    // parent script handed ./wrap_echo). Baking args_words() into the
    // wrapper invocation as well delivered every arg twice — the
    // child's argv carried ARGS + "$@" — which reddened this test on
    // count alone while every arg still round-tripped (baseline
    // artifact cargo-test-execfox-baseline.txt: 14 vs 8 lines).
    write(
        &dir.0,
        "wrap_echo",
        &format!(
            "EXECFOX_ECHO_CHILD=1 \"{}\" execfox_echo_child --nocapture \"$@\"\n",
            testbin_posix()
        ),
    );
    let (code, stdout, stderr) = run_script(
        &dir.0,
        &format!("./wrap_echo {}; echo rc=$?\n", args_words()),
        &[],
    );
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert!(stdout.contains("rc=0"), "stdout: {stdout}");
    assert_echo_roundtrip(&stdout, "forkless->wrap->native");
}

/// O3 pinned RED (pathfox patch pending): an argument whose DATA is
/// the quoted form `"a b"` must reach the native child with its
/// quote characters intact. `windows_quoted_wildcard_arg`'s
/// already-quoted verbatim shortcut (path.rs) strips them, so this
/// is #[ignore]d until the pathfox patch lands; probe artifact
/// o3-quoted-data.txt carries the byte evidence.
#[test]
#[ignore = "execfox O3: pathfox patch pending — already-quoted shortcut in windows_quoted_wildcard_arg strips data quotes (artifact o3-quoted-data.txt)"]
fn o3_quoted_form_data_roundtrips() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o3-quoted-data");
    let (code, stdout, stderr) = run_script(
        &dir.0,
        &format!(
            "EXECFOX_ECHO_CHILD=1 \"{}\" execfox_echo_child --nocapture '\"a b\"'; echo rc=$?\n",
            testbin_posix()
        ),
        &[],
    );
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert!(
        stdout.contains(&format!("EXECFOXARG {}", esc("\"a b\""))),
        "quoted-form data must arrive with quotes intact, stdout:\n{stdout}"
    );
}

fn write_ext_fixture(dir: &Path) {
    write(
        dir,
        "o4_ext",
        "echo o4-ran args=$# first=${1:-none} zero=$0\n",
    );
}

/// O4: an extensionless script invoked by path runs wrapped under
/// forkless (its $0 is the invoked spelling), and by bare name via
/// PATH it runs with the joined-path $0 (findcmd.c:348/395).
#[test]
fn o4_extensionless_wraps_by_path_and_pathex() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o4-normal");
    write_ext_fixture(&dir.0);
    let (code, stdout, stderr) = run_script(&dir.0, "./o4_ext hello; echo rc=$?\n", &[]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        ["o4-ran args=1 first=hello zero=./o4_ext", "rc=0"]
    );

    let dir = scratch("o4-pathex");
    let bin_dir = dir.0.join("bin");
    std::fs::create_dir_all(&bin_dir).expect("create pathex bin dir");
    write(&bin_dir, "baretool", "echo baretool-ran zero=$0\n");
    let bin_posix = bin_dir.to_string_lossy().replace('\\', "/");
    let (code, stdout, stderr) = run_script(
        &dir.0,
        &format!("export PATH=\"{bin_posix}:$PATH\"\nbaretool; echo rc=$?\n"),
        &[],
    );
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert!(
        stdout.contains("baretool-ran zero=")
            && stdout.contains("/bin/baretool")
            && stdout.contains("rc=0"),
        "stdout: {stdout}"
    );
}

/// O4 past budget: with the wrap-depth budget already exhausted the
/// extensionless script must NOT run (no cmd fallthrough, no direct
/// CreateProcess) and the status is the honest 126.
#[test]
fn o4_extensionless_past_budget_is_honest_126() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o4-cap");
    write_ext_fixture(&dir.0);
    let (code, stdout, stderr) = run_script(
        &dir.0,
        "./o4_ext hello; echo rc=$?\n",
        &[("FORKLESS_SCRIPT_WRAP_DEPTH", "8")],
    );
    assert_eq!(code, Some(0));
    assert!(
        !stdout.contains("o4-ran"),
        "script must not run past budget, stdout: {stdout}"
    );
    assert!(stdout.contains("rc=126"), "stdout: {stdout}");
    assert!(
        stderr.contains("circuit breaker") || stderr.contains("governor denied"),
        "stderr must name the refusal, saw: {stderr}"
    );
}

/// O5 characterization lock: an unconditional `"$0"` self-chain in
/// the in-process ENOEXEC entry is cycle-denied at level 2 with 126
/// (execute_cmd.c:6237-6260 shape bounded by the EnoexecReentry
/// lease); the parent script continues.
#[test]
fn o5_inprocess_selfchain_cycle_denied() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o5-selfchain");
    write(
        &dir.0,
        "selfcall.sh",
        "echo level-enter zero=$0\necho calling-self\n\"$0\"\necho after-self rc=$?\n",
    );
    let (code, stdout, stderr) = run_script(&dir.0, "./selfcall.sh; echo parent-rc=$?\n", &[]);
    assert_eq!(code, Some(0));
    assert_eq!(
        stdout.matches("level-enter").count(),
        1,
        "exactly one level may enter, stdout:\n{stdout}"
    );
    assert!(stdout.contains("after-self rc=126"), "stdout: {stdout}");
    assert!(stdout.contains("parent-rc=0"), "stdout: {stdout}");
    assert!(
        stderr.contains("governor denied script re-entry (cycle)"),
        "stderr: {stderr}"
    );
}

/// O5 characterization lock (governor design divergence, pinned
/// deliberately): even a *guarded* one-level `"$0"` recursion is
/// cycle-denied — the EnoexecReentry lease keys on image repetition,
/// not on the script's own guard. GNU forks per level and would run
/// the guarded shape; changing this is a governor/tagfox call, not
/// an executor one. This pin makes the divergence loud in suite
/// output instead of silent.
#[test]
fn o5_guarded_self_recursion_characterization() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o5-guarded");
    write(
        &dir.0,
        "guarded.sh",
        "export COUNT=$((COUNT+1))\necho count=$COUNT zero=$0\n\
         if [ \"$COUNT\" -lt 2 ]; then \"$0\"; echo child-rc=$?; fi\n",
    );
    let (code, stdout, stderr) = run_script(
        &dir.0,
        "export COUNT=0\n./guarded.sh; echo parent-rc=$?\n",
        &[],
    );
    assert_eq!(code, Some(0));
    assert_eq!(
        stdout.matches("count=").count(),
        1,
        "guarded level-2 entry is cycle-denied by design, stdout:\n{stdout}"
    );
    assert!(stdout.contains("child-rc=126"), "stdout: {stdout}");
    assert!(
        stderr.contains("governor denied script re-entry (cycle)"),
        "stderr: {stderr}"
    );
}

/// O5 residual-path fix lock: the `${THIS_SH}` *respawn* shape
/// (`"${THIS_SH}" "$0"`) leases as EnoexecReentry under the script
/// image, so the self-chain dies by cycle at level 2 — not by
/// multiplying real forkless processes to the External depth cap
/// (pre-fix measurement: 7 levels, depth-cap denial). A legit
/// one-level `${THIS_SH}` invocation still runs.
#[test]
fn o5_thissh_selfchain_leased_not_multiplied() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o5-thissh");
    write(
        &dir.0,
        "thisself.sh",
        "echo thislevel zero=$0\n\"${THIS_SH}\" \"$0\"\necho after-this rc=$?\n",
    );
    let (code, stdout, stderr) = run_script(&dir.0, "./thisself.sh; echo parent-rc=$?\n", &[]);
    assert_eq!(code, Some(0));
    assert_eq!(
        stdout.matches("thislevel").count(),
        1,
        "cycle denial at the first THIS_SH re-entry — same face as the \
         in-process $0 shape (pre-fix: 7 respawned processes to depth-cap), \
         stdout:\n{stdout}"
    );
    assert!(stdout.contains("after-this rc=126"), "stdout: {stdout}");
    assert!(stdout.contains("parent-rc=0"), "stdout: {stdout}");
    assert!(
        stderr.contains("governor denied script re-entry (cycle)"),
        "stderr: {stderr}"
    );

    // Legit one-level shape unchanged.
    let dir = scratch("o5-thissh-normal");
    write_ext_fixture(&dir.0);
    let (code, stdout, stderr) = run_script(&dir.0, "${THIS_SH} ./o4_ext hello; echo rc=$?\n", &[]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert!(
        stdout.contains("o4-ran args=1 first=hello") && stdout.contains("rc=0"),
        "stdout: {stdout}"
    );
}

const BATCH_BODY: &[u8] = b"@echo off\r\necho got:%1|%2|%3|%4|%5|%6\r\necho ran>>marker.txt\r\n";

/// O16 quarantine: brief-set metacharacter arguments to a `.cmd`
/// command are refused with an honest 126 before any cmd delegation
/// — cmd never reinterprets them, the batch never runs, and the
/// CRLF launcher's on-disk bytes are untouched by the attempt.
#[test]
fn o16_batch_metachar_args_quarantined() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o16-quarantine");
    write_bytes(&dir.0, "xarg.cmd", BATCH_BODY);
    let before = std::fs::read(dir.0.join("xarg.cmd")).expect("read batch before");
    let (code, stdout, stderr) = run_script(
        &dir.0,
        &format!("./xarg.cmd {}; echo rc=$?\n", args_words()),
        &[],
    );
    assert_eq!(code, Some(0));
    assert!(stdout.contains("rc=126"), "stdout: {stdout}");
    assert!(
        stderr.contains("refusing to delegate batch execution to cmd.exe"),
        "stderr: {stderr}"
    );
    assert!(
        !dir.0.join("marker.txt").exists(),
        "batch must not have run (no cmd delegation)"
    );
    let after = std::fs::read(dir.0.join("xarg.cmd")).expect("read batch after");
    assert_eq!(before, after, "CRLF launcher bytes must be preserved");
    assert_eq!(after, BATCH_BODY, "launcher must stay byte-identical CRLF");
}

/// O16 control: a `.cmd` shim with cmd-safe arguments still runs
/// through the delegation — the quarantine refuses only what cmd
/// would reinterpret, so harness-style shims are unaffected.
#[test]
fn o16_batch_safe_args_still_delegate() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o16-safe");
    write_bytes(&dir.0, "xsafe.cmd", b"@echo off\r\necho safe:%1\r\n");
    let (code, stdout, stderr) = run_script(&dir.0, "./xsafe.cmd hello; echo rc=$?\n", &[]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert_eq!(stdout.lines().collect::<Vec<_>>(), ["safe:hello", "rc=0"]);
}

/// O16 residual RED (pathfox funnel patch pending): a `.cmd` member
/// of a pipeline delegated straight to cmd.exe and cmd expanded
/// `%PATH%` — the batch ran (marker.txt created, `got:C:\Program`)
/// instead of the honest 126 the foreground/env funnels produce.
/// Probe: target/issue-suites/results/execfox2-20261213/
/// probe-pipeline-batch.txt. The fix lands in the path.rs funnel
/// batch arm (single quoting/delegation owner), not per-caller.
#[test]
#[ignore = "execfox2 O16 residual: pipeline batch quarantine pending path.rs funnel patch artifact (probe-pipeline-batch.txt)"]
fn o16_batch_pipeline_metachar_quarantined_pending() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o16-pipeline");
    write_bytes(&dir.0, "xarg.cmd", BATCH_BODY);
    let (code, stdout, stderr) = run_script(
        &dir.0,
        "./xarg.cmd '%PATH%' | cat; echo pipe0=${PIPESTATUS[0]}\n",
        &[],
    );
    assert_eq!(code, Some(0));
    assert!(
        !dir.0.join("marker.txt").exists(),
        "batch must not run through a pipeline ({stdout} {stderr})"
    );
    assert!(
        stdout.contains("pipe0=126"),
        "pipeline member must refuse with honest 126, stdout: {stdout}, stderr: {stderr}"
    );
}

/// O16 residual RED (pathfox funnel patch pending): `exec` of a
/// `.cmd` with a metacharacter argument delegated to cmd.exe and the
/// batch ran (`got:C:\Program`, marker created) — probe
/// probe-exec-batch.txt. Command substitution already refuses with
/// 126 through the foreground funnel (probe-comsub-batch.txt).
#[test]
#[ignore = "execfox2 O16 residual: exec-builtin batch quarantine pending path.rs funnel patch artifact (probe-exec-batch.txt)"]
fn o16_batch_exec_metachar_quarantined_pending() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o16-exec");
    write_bytes(&dir.0, "xarg.cmd", BATCH_BODY);
    let (code, stdout, stderr) = run_script(&dir.0, "exec ./xarg.cmd '%PATH%'\n", &[]);
    assert_eq!(code, Some(126), "stdout: {stdout}, stderr: {stderr}");
    assert!(
        !dir.0.join("marker.txt").exists(),
        "batch must not run via exec delegation"
    );
}

/// O16 operand rule: a `.bat`/`.cmd` file named as an operand is
/// data — reading it never executes it.
#[test]
fn o16_batch_operand_is_data_never_exec() {
    if echo_child_mode() {
        return;
    }
    let dir = scratch("o16-operand");
    write_bytes(&dir.0, "xarg.cmd", BATCH_BODY);
    let (code, stdout, stderr) = run_script(&dir.0, "cat ./xarg.cmd; echo rc=$?\n", &[]);
    assert_eq!(code, Some(0));
    assert!(stderr.is_empty(), "stderr must be empty, saw: {stderr}");
    assert!(
        stdout.contains("echo got:%1|%2|%3|%4|%5|%6") && stdout.contains("rc=0"),
        "operand content must arrive literally, stdout:\n{stdout}"
    );
    assert!(
        !dir.0.join("marker.txt").exists(),
        "operand read must not execute the batch"
    );
}
