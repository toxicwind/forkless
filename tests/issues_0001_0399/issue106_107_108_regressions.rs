//! Regressions for niubash issues #106 / #107 / #108 (v1.1.2, rubash
//! b4cbcadc). Each test pins the GNU bash 5.3.0(1) baseline the reports
//! quote.
//!
//! #106 — CRLF scripts: the v1.1.1 str::lines() reader accepted CRLF. The
//! question of whether rubash should tolerate CRLF beyond GNU was settled
//! on #731 (owner ruling 2026-10-18, correcting the issue's own premise):
//! **a two-layer contract**. unix builds keep strict GNU parity (GNU bash
//! 5.3.0 rejects a CRLF `if` with a syntax error, rc 2, and keeps the
//! '\r' in heredoc bodies and trailing words — WSL 5.3.0 verified bytes
//! in #731). windows builds keep the #140 product tolerance: the shipped
//! oh-my-niu bundle is 100% CRLF, so the trailing '\r' of a CRLF command
//! line is stripped before lexing (cfg!(windows)-gated) — a deliberate
//! Windows product decision (rubash#140, niubash#120), not a GNU-parity
//! claim. Heredoc BODY lines are the exception (Lane T/AF correction):
//! GNU make_here_document copies them verbatim (make_cmd.c:512/622
//! FASTCOPY; parse.y:2197 read_a_line has no CR branch), so a body's
//! trailing '\r' is data on both layers; only the comparable delimiter
//! test strips it (the header value already lost its CR). A
//! strict-parity opt-in on Windows is a future
//! enhancement, never a default flip. A lone '\r' not followed by '\n'
//! is still ordinary word text on both.
//!
//! #107 — `niu -c -l '<script>'` used to take the option right after `-c`
//! as the command string; GNU reads commands from the FIRST NON-OPTION
//! argument (bash manual, "If the -c option is present ...").
//!
//! #108 — `$(type -t ls)` leaked `file` to the process stdout and assigned
//! an empty string: the `type` dispatch only used the capture-aware path
//! when the command carried an explicit output redirect.

use std::fs;
use std::path::Path;
use std::process::Command;

fn run_rubash(args: &[&str]) -> (String, String, Option<i32>) {
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .args(args)
        .output()
        .expect("run rubash");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    )
}

fn write_crlf_script(rel_name: &str, body: &str) -> std::path::PathBuf {
    let path = Path::new("target").join(rel_name);
    fs::create_dir_all("target").expect("create target dir");
    fs::write(&path, body.replace('\n', "\r\n")).expect("write CRLF script");
    path
}

// ---------------------------------------------------------------------------
// #106/#731 — CRLF scripts: a TWO-LAYER contract (owner ruling on #731,
// 2026-10-18, body clause corrected by Lane T/AF 2026-12-13). windows =
// the #140 product tolerance (the CRLF compound command parses; the
// heredoc delimiter test tolerates the CR, but heredoc BODIES keep
// their trailing '\r' verbatim per make_cmd.c:622 FASTCOPY). unix =
// strict GNU parity (WSL GNU 5.3.0 verified bytes: the CRLF `if` dies
// with `syntax error: unexpected end of file from \`if' command on
// line 1` (rc 2, empty stdout); the CRLF heredoc runs (the delimiter
// matches) but every output line keeps its trailing '\r').
// ---------------------------------------------------------------------------

#[test]
fn crlf_compound_script_platform_contract() {
    let path = write_crlf_script(
        "issue106-compound.niu",
        "if true; then\n  echo compound-ok\nelse\n  echo compound-bad\nfi\n",
    );
    let (stdout, stderr, code) = run_rubash(&[
        "-c",
        &format!(". '{}'", path.to_string_lossy().replace('\\', "/")),
    ]);
    let _ = fs::remove_file(&path);
    if cfg!(windows) {
        // #140 tolerance: the CRLF compound command parses and runs.
        assert_eq!(code, Some(0), "stderr: {stderr}");
        assert_eq!(stdout, "compound-ok\n");
        assert!(
            !stderr.contains("command not found"),
            "compound keywords leaked as commands: {stderr}"
        );
    } else {
        // GNU parity: the CRLF `if` is a syntax error, nothing executes.
        assert_eq!(code, Some(2), "stdout: {stdout:?} stderr: {stderr}");
        assert!(
            stdout.is_empty(),
            "the CRLF compound command must not execute: {stdout:?}"
        );
        assert!(
            stderr.contains("syntax error"),
            "GNU rejects a CRLF `if` with a syntax error: {stderr}"
        );
    }
}

#[test]
fn crlf_heredoc_body_platform_contract() {
    let path = write_crlf_script(
        "issue106-heredoc.niu",
        "cat <<EOF\nhello\nEOF\necho heredoc-done\n",
    );
    let (stdout, stderr, code) = run_rubash(&[
        "-c",
        &format!(". '{}'", path.to_string_lossy().replace('\\', "/")),
    ]);
    let _ = fs::remove_file(&path);
    if cfg!(windows) {
        // #140 tolerance covers command lines and the delimiter test;
        // the body is data (make_cmd.c:622 FASTCOPY): `hello\r` survives,
        // while the `echo heredoc-done` command line loses its CR.
        assert_eq!(code, Some(0), "stderr: {stderr}");
        assert_eq!(stdout, "hello\r\nheredoc-done\n");
    } else {
        // GNU parity: the delimiter matches but every line keeps '\r'
        // (WSL GNU 5.3.0: `hello\r\nheredoc-done\r\n`).
        assert_eq!(code, Some(0), "stderr: {stderr}");
        assert_eq!(stdout, "hello\r\nheredoc-done\r\n");
    }
}

#[test]
fn lone_carriage_return_without_newline_is_still_word_text() {
    // The GNU-fidelity case the v1.1.2 line-reader change was made for:
    // a '\r' NOT followed by '\n' stays part of the word.
    let (stdout, _stderr, code) = run_rubash(&[
        "-c",
        "set \"\"$'\\r'; [ -z \"$1\" ] || echo got-nonempty; echo rc-$?",
    ]);
    assert_eq!(code, Some(0));
    // GNU bash: `set ""<CR>` makes $1 a bare CR (non-empty).
    assert_eq!(stdout, "got-nonempty\nrc-0\n");
}

// ---------------------------------------------------------------------------
// Lane AO (2026-12-13) — CR in word/data positions: probe battery verdict.
// GNU citations: parse.y:2197 read_a_line (no CR branch; '\r' ordinary
// word data, line ends only at '\n' parse.y:2309); subst.c:6682
// read_comsub appends pipe bytes verbatim (subst.c:6759) and strips
// trailing '\n' only (subst.c:6775) — the CR-before-LF pop is
// `#ifdef __MSYS__` (subst.c:6788-6797), i.e. forkless's windows capture
// trim mirrors MSYS-mode GNU (the niubash#120 product layer), it is not
// a data-path strip bug. Binary pipe data passes through byte-exact
// (probe c3: `printf 'a\\0b\\r\\nc' | cat | od` == GNU, sill
// crlf-binary-pipe live PASS 2026-12-13; results.json's FAIL is stale).
// ---------------------------------------------------------------------------

#[test]
fn subst_lone_cr_is_word_data_both_layers() {
    // alike-subst-lone-cr (d1): a lone trailing CR not followed by LF is
    // preserved by read_comsub's newline strip on both layers.
    let (stdout, stderr, code) = run_rubash(&[
        "-c",
        "x=$(printf 'a\\r'); printf '%s' \"${#x}\"",
    ]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "2");
}

#[test]
fn subst_cr_before_lf_platform_contract() {
    // d2 (O8-S2 producer distinction): `x=$(printf 'a\r\n')` — printf
    // is a forkless BUILTIN producer (LF-canonical), so its CR is data
    // on every platform (GNU subst.c:6775 strips '\n' only; cr-816
    // NIT-2 closed). The __MSYS__ CR pop (subst.c:6788, #120 relief)
    // now applies ONLY to Native (.exe) producers via
    // ProducerClass-tagged capture trim — pinned in
    // substitution_metadata::readback_producer_distinction_*.
    let (stdout, stderr, code) = run_rubash(&[
        "-c",
        "x=$(printf 'a\\r\\n'); printf '%s' \"${#x}\"",
    ]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "2", "builtin producer keeps CR (GNU parity): {stdout:?}");
}

/// O8-S2 native side of the distinction above: a Native (.exe)
/// producer's CRLF pair is still compensated at capture AND at `read`
/// (#120 relief, subst.c:6788 __MSYS__ branch mirrored for native
/// producers only). Gated on the owned coreutils printf.exe.
#[test]
fn subst_cr_before_lf_native_producer_compensated() {
    if !cfg!(windows) {
        return;
    }
    let printf_exe = "C:/Program Files/coreutils/bin/printf.exe";
    if !Path::new(printf_exe).exists() {
        return;
    }
    let (stdout, stderr, code) = run_rubash(&[
        "-c",
        "x=$(\"/c/Program Files/coreutils/bin/printf.exe\" 'a\\r\\n'); printf '%s' \"${#x}\"",
    ]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(
        stdout, "1",
        "Native producer capture compensated (#120): {stdout:?}"
    );
    let (stdout, stderr, code) = run_rubash(&[
        "-c",
        "\"/c/Program Files/coreutils/bin/printf.exe\" 'x\\r\\n' | { read v; printf '%s' \"${#v}\"; }",
    ]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(
        stdout, "1",
        "Native producer read compensated: {stdout:?}"
    );
}

#[test]
fn mid_token_cr_is_word_data_both_layers() {
    // b1: a CR inside a word (not before LF) is word data everywhere —
    // the windows line-tolerance strip only sees the physical line's
    // trailing CR (lexer push_main_line), never mid-token bytes.
    let (stdout, stderr, code) = run_rubash(&["-c", "x=$'a\\rb'; printf '%s' \"${#x}\""]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "3");
}

// ---------------------------------------------------------------------------
// #107 — `bash -c` option parsing follows GNU "first non-option argument"
// ---------------------------------------------------------------------------

#[test]
fn c_flag_skips_leading_login_option() {
    let (stdout, stderr, code) = run_rubash(&["-c", "-l", "echo hi"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "hi\n");
}

#[test]
fn c_flag_skips_leading_posix_option() {
    let (stdout, stderr, code) = run_rubash(&["-c", "--posix", "echo posix-ok"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "posix-ok\n");
}

#[test]
fn c_flag_without_command_string_is_a_usage_error() {
    // GNU 5.3.0: `bash -c` -> "bash: -c: option requires an argument", rc 2.
    // rubash#3254: GNU prints argv[0] verbatim, and the harness invokes
    // by full path, so the expected name is the binary path.
    let (stdout, stderr, code) = run_rubash(&["-c"]);
    let bin = env!("CARGO_BIN_EXE_forkless");
    assert_eq!(code, Some(2));
    assert!(stdout.is_empty());
    assert_eq!(stderr, format!("{bin}: -c: option requires an argument\n"));
}

#[test]
fn c_flag_command_string_still_binds_argv0_and_positionals() {
    let (stdout, stderr, code) = run_rubash(&["-c", "echo $0,$1,$2", "prog", "one", "two"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "prog,one,two\n");
}

// ---------------------------------------------------------------------------
// #108 — `type` output must reach the command-substitution capture
// ---------------------------------------------------------------------------

#[test]
fn type_t_in_command_substitution_is_captured() {
    let (stdout, stderr, code) = run_rubash(&["-c", "A=$(type -t ls); echo \"A=[$A]\""]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "A=[file]\n");
}

#[test]
fn type_t_builtin_target_in_command_substitution_is_captured() {
    let (stdout, stderr, code) = run_rubash(&["-c", "A=$(type -t cd); echo \"A=[$A]\""]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "A=[builtin]\n");
}

#[test]
fn type_t_explicit_redirect_still_works() {
    let output_path = Path::new("target").join("issue108-type-redirect.txt");
    let _ = fs::remove_file(&output_path);
    let (stdout, stderr, code) = run_rubash(&[
        "-c",
        &format!(
            "type -t ls > {}",
            output_path.to_string_lossy().replace('\\', "/")
        ),
    ]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(
        stdout.is_empty(),
        "redirected type leaked to stdout: {stdout}"
    );
    let contents = fs::read_to_string(&output_path).expect("read redirect target");
    let _ = fs::remove_file(&output_path);
    assert_eq!(contents, "file\n");
}
