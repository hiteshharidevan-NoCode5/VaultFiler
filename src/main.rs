use std::path::PathBuf;
use vaultfiler::VaultFilerApp;

fn main() -> eframe::Result<()> {
    let start_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));

    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "VaultFiler",
        options,
        Box::new(|_cc| Ok(Box::new(VaultFilerApp::new(start_dir)))),
    )
}
