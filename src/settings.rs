//! Keeping the layout between runs, and as files of its own.
use crate::drawer::Drawer;
use std::path::{Path, PathBuf};

pub fn folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("DrawerStudio")
}
pub fn text(d: &Drawer) -> String { serde_json::to_string_pretty(d).expect("a layout is plain data") }
pub fn read(path: &Path) -> Result<Drawer, String> {
    let data = std::fs::read(path).map_err(|e| format!("That file could not be opened: {e}"))?;
    let mut d: Drawer = serde_json::from_slice(&data).map_err(|_| "That file is not a Drawer Studio layout.".to_string())?;
    d.tidy();
    Ok(d)
}
pub fn write(path: &Path, d: &Drawer) -> std::io::Result<()> {
    // Written beside it first, so a crash cannot leave half a file.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text(d))?;
    std::fs::rename(tmp, path)
}
pub fn save(folder: &Path, d: &Drawer) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    write(&folder.join("drawer.json"), d)
}
/// The last layout; the example the first time. One that cannot be read is set aside, not lost.
pub fn load(folder: &Path) -> Drawer {
    let file = folder.join("drawer.json");
    if !file.exists() { return Drawer::example(); }
    read(&file).unwrap_or_else(|_| {
        let _ = std::fs::rename(&file, folder.join("drawer-unreadable.json"));
        Drawer::example()
    })
}
