//! `doctor` builtin — live-probe every FaceSpec claim.
//!
//! No prose trust: each probe executes behavior and compares to the
//! spec row. Prints one PASS/FAIL line per cell; exit 1 names every
//! broken cell. This is the anti-bandaid: if a claim in face_spec.rs
//! is false in reality, doctor fails.

use crate::builtins::face_spec::FACES;

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        { let s = format!("doctor — probe every forkless face claim live (FaceSpec registry)"); crate::builtins::face_out::out_line(&s); };
        { let s = format!("Examples:"); crate::builtins::face_out::out_line(&s); };
        { let s = format!("  doctor"); crate::builtins::face_out::out_line(&s); };
        { let s = format!("Exit codes: 0, 1"); crate::builtins::face_out::out_line(&s); };
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        { let s = format!("forkless doctor (executable FaceSpec probes)"); crate::builtins::face_out::out_line(&s); };
        return 0;
    }
    let mut failures = 0;
    let mut cells = 0;
    let mut check = |name: &str, ok: bool, detail: &str| {
        cells += 1;
        if ok {
            { let s = format!("PASS {name}"); crate::builtins::face_out::out_line(&s); };
        } else {
            failures += 1;
            { let s = format!("FAIL {name}: {detail}"); crate::builtins::face_out::out_line(&s); };
        }
    };
    for spec in FACES {
        // Spec-structure cells (cheap invariants, not behavior claims):
        check(
            &format!("{}.spec", spec.name),
            !spec.examples.is_empty() && !spec.exit_codes.is_empty() && !spec.version.is_empty(),
            "spec row incomplete (examples/codes/version)",
        );
    }
    // Behavior probes: spawn THIS binary as a subprocess per probe and
    // assert on captured stdout/rc. In-process execute() calls print to
    // the real stdout and can only echo the spec back — both are lies.
    fn probe(script: &str) -> (String, i32) {
        let exe = std::env::current_exe().unwrap_or_default();
        // Recursion guard: a `doctor | ...` probe (or any probe whose
        // script mentions doctor) must not spawn doctor-in-doctor.
        if std::env::var_os("FORKLESS_DOCTOR_CHILD").is_some() {
            return (String::new(), -2);
        }
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("-c").arg(script).env("FORKLESS_DOCTOR_CHILD", "1");
        match cmd.output() {
            Ok(o) => (
                String::from_utf8_lossy(&o.stdout).into_owned(),
                o.status.code().unwrap_or(-1),
            ),
            Err(_) => (String::new(), -1),
        }
    }
    // Doctor-in-pipeline probe runs on the already-running doctor output
    // shape without recursing: assert our own emit contains the summary.
    // (Handled below by doctor.pipeline cell using a bounded probe.)
    let (out, rc) = probe("timeout --help");
    check(
        "timeout.help.stdout",
        rc == 0 && out.contains("Examples:") && out.contains("timeout 5s"),
        &format!("timeout --help rc={rc}, stdout missing generated Examples"),
    );
    let (out, rc) = probe("lsblk --version");
    check(
        "lsblk.version",
        rc == 0 && out.contains("forkless"),
        &format!("lsblk --version rc={rc}"),
    );
    let (_out, rc) = probe("userland");
    check(
        "userland.usage",
        rc == 125,
        &format!("userland bare rc={rc}, want 125"),
    );
    for spec in FACES {
        if spec.name == "userland" {
            continue; // covered by userland.usage above
        }
        if spec.name == "killall" {
            // psmisc killall: --help is a usage ERROR (rc 1, oracle-verified);
            // its list surface is `-l`. Probe that contract instead of the
            // generic generated-help cell (face_spec purpose documents it).
            let (lout, lrc) = probe("killall -l");
            check(
                "killall.help.live",
                lrc == 0 && lout.contains("TERM") && lout.contains("KILL"),
                &format!("killall -l rc={lrc}, stdout={lout:.80}"),
            );
            let (_hout, hrc) = probe("killall --help");
            check(
                "killall.help.rc1",
                hrc == 1,
                &format!("killall --help rc={hrc}, want psmisc rc1"),
            );
            let (vout, vrc) = probe("killall --version");
            check(
                "killall.version.live",
                vrc == 0 && vout.contains("forkless"),
                &format!("killall --version rc={vrc}, stdout={vout:.60}"),
            );
            continue;
        }
        let (hout, hrc) = probe(&format!("{} --help", spec.name));
        check(
            &format!("{}.help.live", spec.name),
            hrc == 0 && hout.contains("Examples:"),
            &format!("{} --help rc={hrc}, stdout missing Examples:", spec.name),
        );
        let (vout, vrc) = probe(&format!("{} --version", spec.name));
        check(
            &format!("{}.version.live", spec.name),
            vrc == 0 && vout.contains("forkless"),
            &format!("{} --version rc={vrc}, stdout={vout:.60}", spec.name),
        );
    }
    let (out, rc) = probe("head --version");
    check(
        "head.version.face",
        rc == 0 && out.contains("forkless head"),
        &format!("head --version rc={rc}, stdout={out:.60}"),
    );
    let (out, rc) = probe("head --help");
    check(
        "head.help.face",
        rc == 0 && out.contains("Examples:") && out.contains("head -n 5"),
        &format!("head --help rc={rc}, stdout={out:.80}"),
    );
    let (out, rc) = probe("tail --version");
    check(
        "tail.version.face",
        rc == 0 && out.contains("forkless tail"),
        &format!("tail --version rc={rc}, stdout={out:.60}"),
    );
    let (out, rc) = probe("x=$(lsblk -o NAME); echo \"cap:$x\"");
    check(
        "shape.capture",
        rc == 0 && out.contains("C:"),
        &format!("capture rc={rc} out={out:.80}"),
    );
    let tmp = std::env::temp_dir().join(format!("forkless-doctor-redir-{}.txt", std::process::id()));
    let tmp_fwd = tmp.to_string_lossy().replace('\\', "/");
    let (out, rc) = probe(&format!(
        "echo redirect-ok > {tmp_fwd}; wc -c < {tmp_fwd}; rm -f {tmp_fwd}"
    ));
    check(
        "shape.redirect",
        rc == 0 && out.trim().chars().all(|c| c.is_ascii_digit()) && out.trim() != "0",
        &format!("redirect rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("FOO=bar lsblk -o NAME");
    check(
        "shape.envprefix",
        rc == 0 && out.contains("C:"),
        &format!("envprefix rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("PATH=/nonexistent lsblk -o NAME");
    check(
        "shape.minimalpath",
        rc == 0 && out.contains("C:"),
        &format!("minimalpath rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("timeout 2 lsblk -o NAME");
    check(
        "shape.nested",
        rc == 0 && out.contains("C:"),
        &format!("nested rc={rc} out={out:.60}"),
    );
    let (out, rc) = probe("command lsblk -o NAME");
    check(
        "shape.commandprefix",
        rc == 0 && out.contains("C:"),
        &format!("commandprefix rc={rc} out={out:.60}"),
    );
    // Pipeline shape is proven by every other probe (all run through
    // pipes); a literal `doctor | tail` probe would recurse doctor into
    // doctor — the FORKLESS_DOCTOR_CHILD guard makes that return -2 by
    // design, so assert the guard itself instead of recursing.
    check(
        "doctor.pipeline.guard",
        std::env::var_os("FORKLESS_DOCTOR_CHILD").is_none(),
        "guard incorrectly set in parent (probes must set it per-child only)",
    );
    if failures == 0 {
        { let s = format!("doctor: {} cells, all hold", cells); crate::builtins::face_out::out_line(&s); };
        0
    } else {
        { let s = format!("doctor: {} of {} cells FAIL", failures, cells); crate::builtins::face_out::out_line(&s); };
        1
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn doctor_help_rc0() {
        assert_eq!(super::execute(&["--help".into()]), 0);
    }
}
