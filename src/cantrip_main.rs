// A GUI program on Windows, so launching Cantrip opens no console window (#850).
// Commands run from a terminal attach to it (`windows::attach_parent_console`).
#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

// The legacy build target shares this entry point.
include!("main.rs");
