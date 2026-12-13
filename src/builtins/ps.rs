//! `ps` face (forkless native face, lsblk-family).
//!
//! Windows/gash PATH had no `ps` at all (no builtin, no PATH hit: Git
//! usr/bin ships ps.exe but that dir is not on PATH). This face
//! enumerates processes via Toolhelp32 snapshot (PID, PPID, exe name).
//! Columns: PID, PPID, COMMAND, COMM (subset of procps; unknown -o
//! columns error like GNU). No %CPU/%MEM/USER/STAT — those are not
//! cheaply available from Toolhelp and are not faked. `--version`/
//! `--help` follow the FaceSpec faces.

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("ps").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("ps").unwrap()
            )
        );
        return 0;
    }
    let mut cols: Vec<String> = vec!["PID".into(), "PPID".into(), "COMMAND".into()];
    let mut wanted: Vec<u32> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "aux" {
            i += 1;
        } else if a == "-o" {
            let Some(v) = args.get(i + 1) else {
                eprintln!("ps: option requires an argument -- 'o'");
                return 1;
            };
            cols = v
                .split(',')
                .map(|s| s.trim().to_ascii_uppercase())
                .collect();
            i += 2;
        } else if let Some(v) = a.strip_prefix("-o") {
            cols = v
                .split(',')
                .map(|s| s.trim().to_ascii_uppercase())
                .collect();
            i += 1;
        } else if a == "-p" {
            let Some(v) = args.get(i + 1) else {
                eprintln!("ps: option requires an argument -- 'p'");
                return 1;
            };
            for p in v.split(',') {
                match p.trim().parse::<u32>() {
                    Ok(n) => wanted.push(n),
                    Err(_) => {
                        eprintln!("ps: unknown pid: {p}");
                        return 1;
                    }
                }
            }
            i += 2;
        } else if let Some(v) = a.strip_prefix("-p") {
            match v.parse::<u32>() {
                Ok(n) => wanted.push(n),
                Err(_) => {
                    eprintln!("ps: unknown pid: {v}");
                    return 1;
                }
            }
            i += 1;
        } else if a.starts_with('-')
            && a.len() > 1
            && a[1..]
                .chars()
                .all(|c| matches!(c, 'e' | 'f' | 'l' | 'x' | 'a' | 'u'))
        {
            // Bundled flag clusters (-ef, -aux handled above via 'aux'
            // operand, -elf ...): all-process listing, no column change.
            i += 1;
        } else if a.starts_with('-') {
            eprintln!("ps: unknown option '{a}'");
            return 1;
        } else {
            match a.parse::<u32>() {
                Ok(n) => {
                    wanted.push(n);
                    i += 1;
                }
                Err(_) => {
                    eprintln!("ps: unknown operand: {a}");
                    return 1;
                }
            }
        }
    }
    for c in &cols {
        if !matches!(c.as_str(), "PID" | "PPID" | "COMMAND" | "COMM") {
            eprintln!("ps: unknown column: {c}");
            return 1;
        }
    }
    let rows = enumerate();
    if rows.is_empty() {
        eprintln!("ps: no processes enumerated");
        return 1;
    }
    println!("{}", cols.join("  "));
    let mut shown = 0usize;
    for (pid, ppid, comm) in &rows {
        if !wanted.is_empty() && !wanted.contains(pid) {
            continue;
        }
        shown += 1;
        let vals: Vec<String> = cols
            .iter()
            .map(|c| match c.as_str() {
                "PID" => pid.to_string(),
                "PPID" => ppid.to_string(),
                "COMMAND" | "COMM" => comm.clone(),
                _ => String::new(),
            })
            .collect();
        println!("{}", vals.join("  "));
    }
    if shown == 0 {
        eprintln!("ps: no such process");
        return 1;
    }
    0
}

#[cfg(windows)]
pub(crate) fn enumerate() -> Vec<(u32, u32, String)> {
    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }
    extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> isize;
        fn Process32FirstW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn CloseHandle(h_object: isize) -> i32;
    }
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    let mut rows = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == -1 {
            return rows;
        }
        let mut entry = ProcessEntry32W {
            dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
            cnt_usage: 0,
            th32_process_id: 0,
            th32_default_heap_id: 0,
            th32_module_id: 0,
            cnt_threads: 0,
            th32_parent_process_id: 0,
            pc_pri_class_base: 0,
            dw_flags: 0,
            sz_exe_file: [0; 260],
        };
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let end = entry
                    .sz_exe_file
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(260);
                let comm = String::from_utf16_lossy(&entry.sz_exe_file[..end]);
                rows.push((entry.th32_process_id, entry.th32_parent_process_id, comm));
                entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    rows.sort_by_key(|r| r.0);
    rows
}

#[cfg(not(windows))]
pub(crate) fn enumerate() -> Vec<(u32, u32, String)> {
    // /proc fallback: pid from dirname, ppid+comm from stat (best effort).
    let mut rows = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return rows;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(ent.path().join("stat")) else {
            continue;
        };
        let comm = stat
            .split('(')
            .nth(1)
            .and_then(|s| s.split(')').next())
            .unwrap_or_default()
            .to_string();
        let rest: Vec<&str> = stat
            .rsplit(')')
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        let ppid = rest.get(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        rows.push((pid, ppid, comm));
    }
    rows.sort_by_key(|r| r.0);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_column_rejected() {
        assert_eq!(execute(&["-o".into(), "BOGUS".into()]), 1);
    }

    #[test]
    fn unknown_option_rejected() {
        assert_eq!(execute(&["--bogus".into()]), 1);
    }

    #[test]
    fn unknown_operand_rejected() {
        assert_eq!(execute(&["frobnicate".into()]), 1);
    }
}
