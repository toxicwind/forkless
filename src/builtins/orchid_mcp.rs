//! orchid-mcp shell face — delegates to the repeat-MCP ledger CLI.
//! Registered as a FaceSpec face so `forkless -c "orchid-mcp …"` and
//! in-shell use work identically to the top-level verb (2026-12-16).

pub fn execute(args: &[String]) -> i32 {
    if let Some(first) = args.first().map(|s| s.as_str()) {
        if first == "--help" || first == "-h" {
            println!(
                "forkless orchid-mcp — repeat-to-MCP promotion (3x rule)\n\nExamples:\n  orchid-mcp promote\n  orchid-mcp promote --json\n  orchid-mcp scan --write\n  orchid-mcp stats\n  orchid-mcp record -- <argv...>"
            );
            return 0;
        }
        if first == "--version" || first == "-V" {
            println!("forkless orchid-mcp 0.1.0");
            return 0;
        }
    }
    crate::repeat_mcp::run_cli(args)
}
