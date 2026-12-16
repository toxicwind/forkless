//! orchid-mcp shell face — delegates to the repeat-MCP ledger CLI.
//! Registered as a FaceSpec face so `forkless -c "orchid-mcp …"` and
//! in-shell use work identically to the top-level verb (2026-12-16).

pub fn execute(args: &[String]) -> i32 {
    crate::repeat_mcp::run_cli(args)
}
