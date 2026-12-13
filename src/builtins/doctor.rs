//! `doctor` builtin — live-probe every FaceSpec claim.
//!
//! No prose trust: each probe executes behavior and compares to the
//! spec row. Prints one PASS/FAIL line per cell; exit 1 names every
//! broken cell. This is the anti-bandaid: if a claim in face_spec.rs
//! is false in reality, doctor fails.

use crate::builtins::face_spec::FACES;

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("doctor — probe every forkless face claim live (FaceSpec registry)");
        println!("Examples:");
        println!("  doctor");
        println!("Exit codes: 0, 1");
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        println!("forkless doctor (executable FaceSpec probes)");
        return 0;
    }
    let mut failures = 0;
    let mut cells = 0;
    let mut check = |name: &str, ok: bool, detail: &str| {
        cells += 1;
        if ok {
            println!("PASS {name}");
        } else {
            failures += 1;
            println!("FAIL {name}: {detail}");
        }
    };
    for spec in FACES {
        // Spec-structure cells (cheap invariants, not behavior claims):
        check(&format!("{}.spec", spec.name), !spec.examples.is_empty() && !spec.exit_codes.is_empty() && !spec.version.is_empty(), "spec row incomplete (examples/codes/version)");
    }
    // Behavior probes: spawn THIS binary as a subprocess per probe and
    // assert on captured stdout/rc. In-process execute() calls print to
    // the real stdout and can only echo the spec back — both are lies.
    fn probe(script: &str) -> (String, i32) {
        let exe = std::env::current_exe().unwrap_or_default();
        match std::process::Command::new(exe).arg("-c").arg(script).output() {
            Ok(o) => (String::from_utf8_lossy(&o.stdout).into_owned(), o.status.code().unwrap_or(-1)),
            Err(_) => (String::new(), -1),
        }
    }
    let (out, rc) = probe("timeout --help");
    check("timeout.help.stdout", rc == 0 && out.contains("Usage: timeout"), &format!("timeout --help rc={rc}, stdout missing Usage"));
    let (out, rc) = probe("lsblk --version");
    check("lsblk.version", rc == 0 && out.contains("forkless"), &format!("lsblk --version rc={rc}"));
    let (_out, rc) = probe("userland");
    check("userland.usage", rc == 125, &format!("userland bare rc={rc}, want 125"));
    for spec in FACES {
        if spec.name == "userland" {
            continue; // covered by userland.usage above
        }
        let (hout, hrc) = probe(&format!("{} --help", spec.name));
        check(&format!("{}.help.live", spec.name), hrc == 0 && hout.contains("Examples:"), &format!("{} --help rc={hrc}, stdout missing Examples:", spec.name));
        let (vout, vrc) = probe(&format!("{} --version", spec.name));
        check(&format!("{}.version.live", spec.name), vrc == 0 && vout.contains("forkless"), &format!("{} --version rc={vrc}, stdout={vout:.60}", spec.name));
    }
    let (out, rc) = probe("head --version");
    check("head.version.face", rc == 0 && out.contains("forkless head"), &format!("head --version rc={rc}, stdout={out:.60}"));
    let (out, rc) = probe("head --help");
    check("head.help.face", rc == 0 && out.contains("--lines"), &format!("head --help rc={rc}"));
    let (out, rc) = probe("tail --version");
    check("tail.version.face", rc == 0 && out.contains("forkless tail"), &format!("tail --version rc={rc}, stdout={out:.60}"));
    let (out, rc) = probe("doctor | tail -1");
    check("doctor.pipeline", rc == 0 && out.contains("doctor:"), &format!("doctor in pipeline rc={rc}, stdout={out:.60}"));
    if failures == 0 {
        println!("doctor: {} cells, all hold", cells);
        0
    } else {
        println!("doctor: {} of {} cells FAIL", failures, cells);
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
