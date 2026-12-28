//! Tauri's build step: reads `tauri.conf.json` and makes the app's context and its (empty)
//! permission set.

fn main() {
    tauri_build::build();
}
