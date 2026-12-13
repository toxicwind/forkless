#![allow(dead_code, unused)]
use std::{env, process::Command};

#[test]
fn nested_then_sequential_heredocs_keep_fifo_ownership() {
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg("-c")
        .arg("if true; then cat <<A; fi\none\nA\ncat <<B\ntwo\nB")
        .output()
        .expect("run nested sequential heredoc probe");

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "one\ntwo\n");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[test]
fn unquoted_heredoc_preserves_raw_c0_parameter_payload() {
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg("-c")
        .arg(
            r#"x=$(printf '\025'); cat <<EOF | od -An -tx1
$x
EOF"#,
        )
        .output()
        .expect("run heredoc raw payload probe");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        " 15 0a
"
    );
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[test]
fn crlf_heredoc_body_is_preserved_verbatim() {
    // GNU make_cmd.c:512 make_here_document FASTCOPY (make_cmd.c:622)
    // copies each read_a_line result verbatim (parse.y:2197 read_a_line
    // has no CR branch); redir.c:402 heredoc_write writes raw bytes.
    // A CR before LF in a BODY line is data, not line-ending syntax:
    // `x\r\n` in the body must reach stdout as `x\r\n`. The command-line
    // CRLF tolerance (niubash#106) applies to the header/delimiter
    // comparison only, never to body bytes.
    let script_path = "target/rubash-crlf-heredoc-body.sh";
    std::fs::write(
        script_path,
        b"cat <<EOF\nx\r\nsecond\r\nEOF\necho after\n".as_slice(),
    )
    .expect("write CRLF heredoc body probe script");
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg(script_path)
        .output()
        .expect("run CRLF heredoc body probe");
    let _ = std::fs::remove_file(script_path);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"x\r\nsecond\r\nafter\n".as_slice());
    assert_eq!(output.stderr, "".as_bytes());
}

#[test]
fn dash_heredoc_tab_kill_with_crlf_delimiter_terminates_and_preserves_cr() {
    // <<- (make_cmd.c:587-597 kill_leading): leading tabs are killed on
    // body and delimiter lines, but a CR data byte in the body survives.
    // All-CRLF script: WSL GNU Bash 5.3 terminates on `\tEOF\r\n` because
    // the header delimiter word itself carries the CR (make_cmd.c:602
    // compares against redir_len including it); forkless strips CR on
    // the command/header line (niubash#106), so the comparable delimiter
    // test strips the trailing CR while the body keeps it verbatim.
    let script_path = "target/rubash-crlf-heredoc-dash.sh";
    std::fs::write(
        script_path,
        b"cat <<-EOF\r\n\tbodyline\r\n\tEOF\r\necho after\r\n".as_slice(),
    )
    .expect("write CRLF <<- heredoc probe script");
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg(script_path)
        .output()
        .expect("run CRLF <<- heredoc probe");
    let _ = std::fs::remove_file(script_path);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"bodyline\r\nafter\n".as_slice());
    assert_eq!(output.stderr, "".as_bytes());
}

#[test]
fn unterminated_heredoc_with_backslash_newline_warns_at_last_physical_line() {
    // rubash#1028: file lines 1-5 arbitrary, `cat <<EOF` on line 6, body
    // `line1\` + `line2`, no terminator. GNU bash 5.3.20 prints the joined
    // body `line1line2` and warns at line 8 (the last PHYSICAL body line:
    // read_a_line joins `\<newline>` while collecting, parse.y) with
    // "at line 6" naming the gather line (make_cmd.c:626).
    let script_path = "target/rubash-1028-heredoc-backslash-warn.sh";
    std::fs::write(
        script_path,
        "# line1\n# line2\n# line3\n# line4\n# line5\ncat <<EOF\nline1\\\nline2\n",
    )
    .expect("write heredoc warning probe script");
    let output = Command::new(env!("CARGO_BIN_EXE_forkless"))
        .arg(script_path)
        .output()
        .expect("run heredoc backslash-newline warning probe");
    let _ = std::fs::remove_file(script_path);

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "line1line2\n");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(
            "line 8: warning: here-document at line 6 delimited by end-of-file (wanted `EOF')"
        ),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
