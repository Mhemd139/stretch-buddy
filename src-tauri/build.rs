const COMMANDS: &[&str] = &[
    "show",
    "hide",
    "schedule",
    "open_in_calendar",
    "status",
    "set_stretch",
    "set_position",
    "set_startup",
    "connect_calendar",
    "disconnect_calendar",
    "stretch_now",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("failed to run tauri-build");
}
