//! Boundary contract — invariant B: POSIX forms are usable at every edge.
//!
//! Three sub-boundaries, each with positive (POSIX form works) and negative
//! (the wrong form must NOT appear / the old bug must NOT resurface) cases:
//!
//! B①  in-shell semantics: redirect targets, `cd`, `pwd`, `$PWD`, `$(pwd)`
//!     accept POSIX operands and RENDER POSIX (`/<drive>/…`, the #537/#556
//!     contract — the msys persona has no native-spelling mode);
//! B②  winuxcmd tool operands: explicit POSIX path arguments (`/c/...`,
//!     `/d/...`) work for the file tools, and the child-command lookup of
//!     env/timeout/xargs/find -exec resolves its sub-command;
//! B③  the env channel: a POSIX-form value (including PWD) reaches children
//!     verbatim — the engine adds no path conversion at spawn (GNU-faithful
//!     import/export, docs/issue329-path-form-policy-analysis.md option A).
//!
//! CONTRACT tests: expected green on current master. The known red edges
//! are filed separately and deliberately NOT pinned here — except bare
//! `cd /c` under a configured shell root, which rubash#566 fixed and pinned
//! in issue566_bare_drive_root_enoent_regressions.rs (winuxcmd `find`
//! start-path operands remain open, WinuxCmd#1170).
//!
//! B② legs need the installed winuxcmd toolchain (WINUXCMD_HOME) and skip
//! with a note elsewhere, e.g. CI.
//!
//! The contract's verification target IS the Windows-native behavior: the
//! file is `#![cfg(windows)]`-gated as a whole. unix CI only verifies
//! compilation (the file cfg-strips to an empty test binary there), not the
//! cases — the cases need a Windows runner.

#![cfg(windows)]

use std::path::Path;
use std::process::Command;

fn run_rubash(script: &str, extra_env: &[(&str, &str)]) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forkless"));
    command.args(["-c", script]);
    for (name, value) in extra_env {
        command.env(name, value);
    }
    let output = command.output().expect("spawn rubash");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn scratch_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rubash-bc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn to_posix_form(path: &Path) -> String {
    let win = path.to_string_lossy().replace('\\', "/");
    format!(
        "/{}/{}",
        (win.as_bytes()[0] as char).to_ascii_lowercase(),
        &win[3..]
    )
}

fn winuxcmd_home() -> Option<String> {
    if let Ok(home) = std::env::var("WINUXCMD_HOME") {
        if !home.is_empty() && Path::new(&home).is_dir() {
            return Some(home);
        }
    }
    None
}

/// B① POSITIVE: after `cd` to a POSIX operand, `$PWD`, `$(pwd)`, `pwd -P`
/// and `cd -`/OLDPWD all render the POSIX `/<drive>/…` form, and POSIX-form
/// redirection targets land on the same file the native spelling names.
#[test]
fn shell_renders_posix_after_posix_cd_and_redirection() {
    if !cfg!(windows) {
        return; // the /<drive>/ persona is a Windows boundary
    }
    let scratch = scratch_dir("posix-render");
    let posix = to_posix_form(&scratch);
    let script = format!(
        "cd '{posix}' || exit 9; \
         echo p1=\"$PWD\"; echo p2=\"$(pwd)\"; echo p3=\"$(pwd -P)\"; \
         [[ \"$PWD\" == \"$(pwd)\" ]] || exit 8; \
         echo data > redir.txt; \
         echo more >> '{posix}/redir.txt'; \
         cat '{posix}/redir.txt' | grep -c data | grep -q 1 || exit 7; \
         cat redir.txt | grep -q more || exit 6"
    );
    let (code, stdout, stderr) = run_rubash(&script, &[]);
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    for tag in ["p1", "p2", "p3"] {
        let value = stdout
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{tag}=")))
            .unwrap_or_else(|| panic!("missing {tag} in {stdout:?}"));
        assert!(
            value.starts_with('/') && !value.contains(':') && !value.contains('\\'),
            "{tag}={value:?} is not POSIX form — the shell rendered a native \
             spelling (violates the #537/#556 contract)"
        );
        assert!(
            value.starts_with(&posix),
            "{tag}={value:?} does not name the scratch dir {posix}"
        );
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// B① NEGATIVE ×2: (a) a native `D:/…` operand is ACCEPTED by cd (both
/// forms are input dialects) but still renders POSIX afterwards; (b) the
/// host native-style variables are inert for PWD — the pre-#537 hatch must
/// stay retired.
#[test]
fn native_cd_operand_accepted_and_style_vars_stay_inert() {
    if !cfg!(windows) {
        return;
    }
    let scratch = scratch_dir("native-cd");
    let native = scratch.to_string_lossy().replace('\\', "/");
    let (code, stdout, stderr) = run_rubash(
        &format!("cd '{native}' || exit 9; echo after=\"$PWD\""),
        &[
            ("WINUXSH_SHELL_PATH_STYLE", "native"),
            ("NIU_SHELL_PATH_STYLE", "native"),
            ("__RUBASH_PATH_STYLE", "native"),
        ],
    );
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    let value = stdout
        .lines()
        .find_map(|line| line.strip_prefix("after="))
        .expect("after= line");
    assert!(
        value.starts_with('/') && !value.contains(':'),
        "cd 'D:/...' rendered {value:?} — POSIX input dialect broken or the \
         native-style hatch is back (#537/#556)"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// B② POSITIVE: the installed winuxcmd tools accept explicit POSIX path
/// operands (`touch`/`ls` file operands, `env`+`timeout`+`xargs`
/// sub-command resolution, `find -exec` child lookup) — the POSIX operand
/// dialect of the tool layer.
#[test]
fn winuxcmd_tools_accept_posix_operands() {
    if !cfg!(windows) {
        return;
    }
    let Some(home) = winuxcmd_home() else {
        eprintln!("skipping: winuxcmd installation not found (set WINUXCMD_HOME)");
        return;
    };
    let bin = Path::new(&home).join("usr").join("bin");
    let scratch = scratch_dir("tool-posix");
    let posix = to_posix_form(&scratch);
    let bin_str = bin.to_string_lossy().replace('\\', "/");
    let inherited_path = std::env::var("PATH").unwrap_or_default();
    let script_path = format!("{bin_str};{inherited_path}");
    let run_with_tool_path = |script: &str| run_rubash(script, &[("PATH", script_path.as_str())]);
    let tool = |name: &str| bin.join(name).to_string_lossy().replace('\\', "/");
    std::fs::write(scratch.join("t1"), b"payload-t1\n").unwrap();

    // touch + ls file operands in POSIX form.
    let (code, stdout, stderr) = run_with_tool_path(&format!(
        "'{touch}' '{posix}/t1' && '{ls}' '{posix}/t1' | grep -q t1 && echo TOUCH_OK",
        touch = tool("touch.exe"),
        ls = tool("ls.exe"),
    ));
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.contains("TOUCH_OK"));

    // env resolves its sub-command through PATH and passes POSIX operands
    // (ls echoes the operand path back for a file operand).
    let (code, stdout, stderr) = run_with_tool_path(&format!(
        "'{env}' ls '{posix}/t1' | grep -q t1 && echo ENV_OK",
        env = tool("env.exe"),
    ));
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.contains("ENV_OK"));

    // timeout finds its child via PATH and forwards the POSIX operand.
    let (code, stdout, stderr) = run_with_tool_path(&format!(
        "'{timeout}' 30 ls '{posix}/t1' | grep -q t1 && echo TIMEOUT_OK",
        timeout = tool("timeout.exe"),
    ));
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.contains("TIMEOUT_OK"));

    // xargs feeds a POSIX operand to its child; find's -exec child lookup
    // resolves the child by name (start path given in the form find itself
    // accepts — see the filed issue for its POSIX start-path gap).
    let (code, stdout, stderr) = run_with_tool_path(&format!(
        "echo '{posix}/t1' | '{xargs}' cat | grep -q payload-t1 && echo XARGS_OK && \
         cd '{posix}' && '{find}' . -name 't1' -exec cat {{}} \\; | grep -q payload-t1 && echo FIND_EXEC_OK",
        xargs = tool("xargs.exe"),
        find = tool("find.exe"),
    ));
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.contains("XARGS_OK"));
    assert!(stdout.contains("FIND_EXEC_OK"));

    let _ = std::fs::remove_dir_all(&scratch);
}

/// B② NEGATIVE: a POSIX path operand is passed through the tool layer
/// VERBATIM — a literal `$`-bearing operand must NOT be re-expanded into a
/// neighboring real path (the #511 family contract, probed at the tool
/// operand boundary rather than the builtin wrapper).
#[test]
fn winuxcmd_ls_literal_dollar_operand_is_not_expanded() {
    if !cfg!(windows) {
        return;
    }
    let Some(home) = winuxcmd_home() else {
        eprintln!("skipping: winuxcmd installation not found (set WINUXCMD_HOME)");
        return;
    };
    let scratch = scratch_dir("tool-verbatim");
    let posix = to_posix_form(&scratch);
    std::fs::write(scratch.join("real.txt"), b"x").unwrap();
    let ls = Path::new(&home)
        .join("usr")
        .join("bin")
        .join("ls.exe")
        .to_string_lossy()
        .replace('\\', "/");
    // The operand '$nosuchvar/real.txt' is single-quoted: GNU ls reports the
    // literal text and never guesses a path. Since rubash#592 the PATH-FORM
    // operand translates at the funnel (the tool boundary sees the Windows
    // spelling), but the `$nosuchvar` component must stay LITERAL — no
    // re-expansion into a neighboring real path is the #511-family contract
    // this unit guards.
    let (code, stdout, stderr) = run_rubash(
        &format!("'{ls}' '{posix}/$nosuchvar/real.txt' 2>&1 | head -1"),
        &[],
    );
    assert_eq!(code, Some(0));
    let combined = format!("{stdout}{stderr}");
    assert!(
        combined.contains("$nosuchvar") && combined.contains("real.txt"),
        "ls diagnostic lost the literal operand: {combined:?}"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// B③ POSITIVE + NEGATIVE (POSIX-aware child class): the env channel carries
/// PWD in the shell's POSIX form to a POSIX-aware child (winuxcmd env)
/// verbatim — no parent-layer conversion re-renders it (the engine adds no
/// path semantics at import/export).
#[test]
fn env_channel_pwd_reaches_posix_child_verbatim() {
    if !cfg!(windows) {
        return;
    }
    let Some(_home) = winuxcmd_home() else {
        eprintln!("skipping: winuxcmd installation not found (set WINUXCMD_HOME)");
        return;
    };
    let scratch = scratch_dir("env-pwd");
    let posix = to_posix_form(&scratch);
    let (code, stdout, stderr) = run_rubash(
        &format!("cd '{posix}' || exit 9; echo SUB=\"$PWD\"; env | grep '^PWD='"),
        &[],
    );
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    let shell_pwd = stdout
        .lines()
        .find_map(|line| line.strip_prefix("SUB="))
        .expect("SUB= line");
    assert_eq!(
        shell_pwd, posix,
        "shell PWD {shell_pwd:?} is not the POSIX scratch form"
    );
    let env_line = stdout
        .lines()
        .find(|line| line.starts_with("PWD="))
        .expect("PWD= line in env output");
    assert_eq!(
        env_line,
        &format!("PWD={posix}"),
        "env channel re-rendered PWD ({env_line:?}) — the engine must pass env \
         values verbatim at spawn"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// B③ POSITIVE + NEGATIVE (native child class): a native child (cmd.exe)
/// sees the same verbatim POSIX-form PWD — the env channel does not
/// discriminate by child dialect (only argv gets per-dialect treatment).
#[test]
fn env_channel_pwd_reaches_native_child_verbatim() {
    if !cfg!(windows) {
        return;
    }
    let scratch = scratch_dir("env-pwd-native");
    let posix = to_posix_form(&scratch);
    let (code, stdout, stderr) = run_rubash(
        &format!("cd '{posix}' || exit 9; cmd /c \"set PWD\" | grep '^PWD='"),
        &[],
    );
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    let cmd_line = stdout
        .lines()
        .find(|line| line.starts_with("PWD="))
        .expect("PWD= line from cmd");
    assert_eq!(
        cmd_line,
        &format!("PWD={posix}"),
        "native child saw re-rendered PWD {cmd_line:?} — env channel must stay \
         verbatim for every child class"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// B① POSITIVE (rubash#850): `/cygdrive/<letter>/...` folds to the drive
/// letter for the in-shell faces too — cd, `test -d`, `[[ -d ]]`,
/// `test -f`, and redirect targets all resolve the Cygwin dialect the same
/// way the winuxcmd applets already did. Previously normalization had a
/// /mnt arm but no /cygdrive arm, so the same path answered ENOENT for
/// builtins while `ls`/`cat` resolved it — "one path, two answers". Runs
/// against a scratch dir so it is self-contained (no D:\ dependence).
#[test]
fn cygdrive_forms_resolve_across_in_shell_faces() {
    if !cfg!(windows) {
        return;
    }
    let scratch = scratch_dir("cygdrive");
    let posix = to_posix_form(&scratch); // "/c/<rest>"
                                         // Re-roots the /c/<rest> shell spelling as /cygdrive/c/<rest>.
    let cyg = format!("/cygdrive{}", posix);
    let script = format!(
        "cd '{cyg}' || exit 9; \
         test -d '{cyg}' || exit 10; \
         [[ -d '{cyg}' ]] || exit 11; \
         echo w > '{cyg}/probe.txt'; \
         test -f '{cyg}/probe.txt' || exit 12; \
         cat '{cyg}/probe.txt'"
    );
    let (code, stdout, stderr) = run_rubash(&script, &[]);
    assert_eq!(
        code,
        Some(0),
        "cygdrive path must resolve in every in-shell face; stderr: {stderr}"
    );
    assert!(
        stdout.trim_end().ends_with('w'),
        "redirect target must land through the cygdrive fold: {stdout:?}"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Build a scratch tree whose deepest directory exceeds MAX_PATH (260):
/// nine 32-char components under a temp scratch root. Creation goes
/// through extended-length (`\\?\`) spellings — plain Win32 creation of
/// the over-260 absolute path fails, which is precisely the O18
/// boundary this lane pins. Returns (root, deep_dir, deep_posix).
fn deep_scratch_tree(tag: &str) -> (std::path::PathBuf, std::path::PathBuf, String) {
    let root = scratch_dir(tag);
    let mut deep = root.clone();
    for i in 0..9 {
        deep.push(format!("d{i:02}-{}", "x".repeat(28)));
    }
    let verbatim = format!(r"\\?\{}", deep.display());
    std::fs::create_dir_all(&verbatim).unwrap();
    std::fs::write(format!(r"{verbatim}\marker.txt"), b"DEEP_MARKER\n").unwrap();
    assert!(
        deep.to_string_lossy().len() > 260,
        "deep fixture must exceed MAX_PATH: {}",
        deep.display()
    );
    let posix = to_posix_form(&deep);
    (root, deep, posix)
}

fn remove_deep_tree(root: &Path) {
    let verbatim = format!(r"\\?\{}", root.display());
    let _ = std::fs::remove_dir_all(&verbatim);
    let _ = std::fs::remove_dir_all(root);
}

/// O2: UNC spellings (both slash flavors) and drive-relative `C:rel`
/// words are already valid Win32 argv data; a native child (cmd.exe
/// echo receipt, L4) must receive them byte-identical — the funnel
/// never translates a spelling the child can already open, and a
/// drive-relative word stays data, never an encoded colon name at
/// this boundary. The generic-native funnel receipt is pinned in
/// `executor::path` unit tests (`pathfox_native_argv_*`).
#[test]
fn unc_and_drive_relative_words_reach_native_child_verbatim() {
    if !cfg!(windows) {
        return;
    }
    for (word, shown) in [
        (r"\\nosuchhost\share\file", r"\\nosuchhost\share\file"),
        ("//nosuchhost/share/file", "//nosuchhost/share/file"),
        (r"C:rel\file.txt", r"C:rel\file.txt"),
        ("C:rel/file.txt", "C:rel/file.txt"),
    ] {
        let (code, stdout, stderr) = run_rubash(&format!("cmd /c echo '{word}'"), &[]);
        assert_eq!(code, Some(0), "{word}: stdout {stdout:?} stderr {stderr:?}");
        assert_eq!(
            stdout.trim(),
            shown,
            "native child must receive {word:?} verbatim"
        );
    }
}

/// O2 extended-length forms: a `\\?\...` operand resolves in-shell
/// (`test -f`, `cat`), and `cd` into it renders `$PWD` in the POSIX
/// form — the verbatim prefix is a Win32 artifact of canonicalize and
/// must never leak into the POSIX layer (niubash#659 family).
#[test]
fn verbatim_prefix_operand_resolves_and_pwd_renders_posix() {
    if !cfg!(windows) {
        return;
    }
    let scratch = scratch_dir("verbatim-cd");
    std::fs::write(scratch.join("marker.txt"), b"VMARK\n").unwrap();
    let posix = to_posix_form(&scratch);
    let verbatim = format!(r"\\?\{}", scratch.display());
    let verbatim_marker = format!(r"{verbatim}\marker.txt");
    let script = format!(
        "test -f '\\\\?\\C:\\Windows\\explorer.exe' || exit 9; \
         cd '{verbatim}' || exit 8; \
         [[ \"$PWD\" == '{posix}' ]] || {{ echo \"PWD=$PWD\"; exit 7; }}; \
         cat '{verbatim_marker}'"
    );
    let (code, stdout, stderr) = run_rubash(&script, &[]);
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(
        stdout.contains("VMARK"),
        "verbatim marker must be readable in-shell: {stdout:?}"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Drive-relative data words in-shell: `> 'C:relprobe.txt'` round-trips
/// as data — every shell face reads the POSIX spelling back, backed by
/// the #4150 NTFS colon encoding (the same U+F03A on-disk name Git
/// Bash creates for the same word). The colon is filename data here,
/// never drive syntax.
#[test]
fn drive_relative_word_roundtrips_as_data_in_shell() {
    if !cfg!(windows) {
        return;
    }
    let scratch = scratch_dir("drivrel");
    let posix = to_posix_form(&scratch);
    let (code, stdout, stderr) = run_rubash(
        &format!(
            "cd '{posix}' || exit 9; \
             echo hi > 'C:relprobe.txt' || exit 8; \
             test -f 'C:relprobe.txt' || exit 7; \
             cat 'C:relprobe.txt' | grep -q hi || exit 6; \
             echo REL_OK"
        ),
        &[],
    );
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.contains("REL_OK"));
    assert!(
        scratch.join("C\u{F03A}relprobe.txt").exists(),
        "encoded backing file missing under the POSIX data spelling"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// O18: an absolute path longer than MAX_PATH resolves across the
/// in-shell faces (`test -f`, `cat` operand, redirect input, `cd`)
/// and `$PWD` still renders the exact POSIX form — no `\\?\` prefix,
/// no colon, no backslash leaks into the shell layer.
#[test]
fn deep_absolute_path_resolves_in_shell_faces() {
    if !cfg!(windows) {
        return;
    }
    let (root, _deep, deep_posix) = deep_scratch_tree("deep-faces");
    let script = format!(
        "test -f '{deep_posix}/marker.txt' || exit 9; \
         cat '{deep_posix}/marker.txt' | grep -q DEEP_MARKER || exit 8; \
         cat < '{deep_posix}/marker.txt' | grep -q DEEP_MARKER || exit 7; \
         cd '{deep_posix}' || exit 6; \
         [[ \"$PWD\" == '{deep_posix}' ]] || {{ echo \"PWD=$PWD\"; exit 5; }}; \
         echo DEEP_OK"
    );
    let (code, stdout, stderr) = run_rubash(&script, &[]);
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.contains("DEEP_OK"));
    remove_deep_tree(&root);
}

/// O18 spawn edge: an external child spawned from a >MAX_PATH session
/// cwd must still start — CreateProcess receives the cwd as
/// `lpCurrentDirectory`, and the plain over-260 spelling fails with
/// ERROR_DIRECTORY (probed 2026-12-13: rc 126 for ls/hostname/cmd/py).
/// KERNEL-BLOCKED (pathfox2, probed 2026-12-13): CreateProcess rejects
/// EVERY >MAX_PATH lpCurrentDirectory spelling — plain Win267,
/// extended-length `\\?\` Win267, relative-tail Win267 — and
/// SetCurrentDirectory verbatim fails Win206 (evidence:
/// target/issue-suites/results/pathfox2-20261213/cwdtest-out.txt +
/// cwdtest2-out.txt; registry LongPathsEnabled=0 and no
/// longPathAware manifest on this box). The captain-patch `\\?\`
/// adoption was therefore reverted as a falsified surface; a real fix
/// needs a captain decision (longPathAware manifest + registry, or a
/// junction-alias spawn). Ignored, not deleted: the red cell stays
/// documented with its probe evidence until that decision lands.
#[test]
#[ignore = "O18 kernel-blocked: CreateProcess >MAX_PATH cwd Win267 plain+verbatim+relative (pathfox2 cwdtest evidence)"]
fn external_child_spawns_from_deep_cwd() {
    if !cfg!(windows) {
        return;
    }
    let (root, _deep, deep_posix) = deep_scratch_tree("deep-spawn");
    let (code, stdout, stderr) = run_rubash(
        &format!("cd '{deep_posix}' || exit 9; cmd /c cd >/dev/null && echo SPAWN_OK"),
        &[],
    );
    assert_eq!(code, Some(0), "stdout: {stdout} stderr: {stderr}");
    assert!(
        stdout.contains("SPAWN_OK"),
        "external child must spawn from a >MAX_PATH cwd: {stdout:?}"
    );
    remove_deep_tree(&root);
}
