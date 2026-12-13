//! `lsblk` builtin-compatible command (forkless native face).
//!
//! Windows has no lsblk; this face enumerates disks/partitions/volumes
//! via the shell's own process spawn of `wmic`/`powershell` CIM queries
//! is avoided — instead it reads drive letters + filesystem freespace
//! via std metadata and filesystem types via GetDriveTypeW. Columns:
//! NAME, SIZE, TYPE, FSTYPE, LABEL (subset of GNU lsblk; unknown
//! -o columns error like GNU). `--version`/`--help` follow GNU faces.

pub fn execute(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            crate::builtins::face_spec::help_text(
                crate::builtins::face_spec::by_name("lsblk").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        print!(
            "{}",
            crate::builtins::face_spec::version_text(
                crate::builtins::face_spec::by_name("lsblk").unwrap()
            )
        );
        return 0;
    }
    if args.iter().any(|a| a == "--version") {
        {
            let s = format!("forkless lsblk (native Windows enumeration)");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        {
            let s = format!("Usage: lsblk [-o COLUMNS] [DEVICE...]");
            crate::builtins::face_out::out_line(&s);
        };
        {
            let s = format!("Columns: NAME SIZE TYPE FSTYPE LABEL MOUNTPOINTS");
            crate::builtins::face_out::out_line(&s);
        };
        return 0;
    }
    // Parse -o COLUMNS (comma list, subset validated GNU-style).
    let mut cols: Vec<String> = vec![
        "NAME".into(),
        "SIZE".into(),
        "TYPE".into(),
        "FSTYPE".into(),
        "LABEL".into(),
    ];
    let mut i = 0;
    let mut devices: Vec<String> = Vec::new();
    while i < args.len() {
        let a = &args[i];
        if a == "-o" {
            let Some(v) = args.get(i + 1) else {
                crate::builtins::face_out::err_line(&format!(
                    "lsblk: option requires an argument -- 'o'"
                ));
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
        } else if a.starts_with('-') {
            crate::builtins::face_out::err_line(&format!("lsblk: unknown option '{a}'"));
            return 1;
        } else {
            devices.push(a.clone());
            i += 1;
        }
    }
    for c in &cols {
        if !matches!(
            c.as_str(),
            "NAME" | "SIZE" | "TYPE" | "FSTYPE" | "LABEL" | "MOUNTPOINTS" | "UUID"
        ) {
            crate::builtins::face_out::err_line(&format!("lsblk: unknown column: {c}"));
            return 1;
        }
    }
    let rows = enumerate();
    if rows.is_empty() {
        crate::builtins::face_out::err_line(&format!("lsblk: no block devices enumerated"));
        return 1;
    }
    // Device operands normalize: `C`, `C:`, `C:\`, `C:/` all mean drive C:.
    let norm_dev = |d: &str| -> String {
        let d = d.trim_end_matches(['\\', '/']);
        let d = d.strip_suffix(':').unwrap_or(d);
        d.to_ascii_uppercase()
    };
    let wanted: Vec<String> = devices.iter().map(|d| norm_dev(d)).collect();
    for w in &wanted {
        let hit = rows.iter().any(|(name, ..)| norm_dev(name) == *w);
        if !hit {
            crate::builtins::face_out::err_line(&format!("lsblk: unknown device: {w}"));
            return 1;
        }
    }
    let filter = move |name: &str| wanted.is_empty() || wanted.iter().any(|w| norm_dev(name) == *w);
    // Header
    {
        let s = format!("{}", cols.join("  "));
        crate::builtins::face_out::out_line(&s);
    };
    for (name, size, typ, fstype, label, mount, uuid) in &rows {
        if !filter(name) {
            continue;
        }
        let vals: Vec<String> = cols
            .iter()
            .map(|c| match c.as_str() {
                "NAME" => name.clone(),
                "SIZE" => size.clone(),
                "TYPE" => typ.clone(),
                "FSTYPE" => fstype.clone(),
                "LABEL" => label.clone(),
                "MOUNTPOINTS" => mount.clone(),
                "UUID" => uuid.clone(),
                _ => String::new(),
            })
            .collect();
        {
            let s = format!("{}", vals.join("  "));
            crate::builtins::face_out::out_line(&s);
        };
    }
    0
}

fn human(bytes: u64) -> String {
    const U: &[&str] = &["B", "K", "M", "G", "T"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < U.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes}")
    } else {
        format!("{v:.1}{}", U[u])
    }
}

#[cfg(windows)]
fn drive_type(letter: u8) -> u32 {
    extern "system" {
        fn GetDriveTypeW(lp_root_path_name: *const u16) -> u32;
    }
    let root: Vec<u16> = format!("{}:\\\\", letter as char)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe { GetDriveTypeW(root.as_ptr()) }
}

#[cfg(windows)]
fn volume_label(letter: u8) -> (String, String, String) {
    extern "system" {
        fn GetVolumeInformationW(
            lp_root_path_name: *const u16,
            lp_volume_name_buffer: *mut u16,
            n_volume_name_size: u32,
            lp_volume_serial_number: *mut u32,
            lp_maximum_component_length: *mut u32,
            lp_file_system_flags: *mut u32,
            lp_file_system_name_buffer: *mut u16,
            n_file_system_name_size: u32,
        ) -> i32;
    }
    let root: Vec<u16> = format!("{}:\\\\", letter as char)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut name_buf = vec![0u16; 262];
    let mut fs_buf = vec![0u16; 64];
    let mut serial: u32 = 0;
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            name_buf.as_mut_ptr(),
            name_buf.len() as u32,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs_buf.as_mut_ptr(),
            fs_buf.len() as u32,
        )
    };
    if ok == 0 {
        return (String::new(), String::new(), String::new());
    }
    let dec = |buf: &[u16]| -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    };
    (
        dec(&name_buf),
        dec(&fs_buf),
        format!("{:04X}-{:04X}", serial >> 16, serial & 0xFFFF),
    )
}

fn enumerate() -> Vec<(String, String, String, String, String, String, String)> {
    let mut rows = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let root = format!("{}:\\", letter as char);
            let Ok(md) = std::fs::metadata(&root) else {
                continue;
            };
            let _ = md;
            let dt = drive_type(letter);
            if dt == 0 || dt == 1 {
                continue; // unknown / no root dir
            }
            let typ = match dt {
                2 => "removable",
                3 => "disk",
                4 => "net",
                5 => "rom",
                _ => "disk",
            };
            let size = free_space(&root);
            let (label, fstype, uuid) = volume_label(letter);
            rows.push((
                format!("{}:", letter as char),
                size.map(human).unwrap_or_default(),
                typ.to_string(),
                fstype,
                label,
                root.clone(),
                uuid,
            ));
        }
    }
    #[cfg(not(windows))]
    {
        rows.push((
            "sda".into(),
            String::new(),
            "disk".into(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ));
    }
    rows
}

#[cfg(windows)]
fn free_space(root: &str) -> Option<u64> {
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_total_number_of_free_bytes: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_available_bytes: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    let (mut total, mut free) = (0u64, 0u64);
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    (ok != 0 && total > 0).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_formats() {
        assert_eq!(human(512), "512");
        assert_eq!(human(2048), "2.0K");
    }

    #[test]
    fn unknown_column_rejected() {
        assert_eq!(execute(&["-o".into(), "BOGUS".into()]), 1);
    }
}
