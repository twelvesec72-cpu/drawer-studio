//! The bigger network: fetched once, only when asked for, and checked before it is used.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Arc};
use std::time::Duration;

const FROM: &str = "https://github.com/danielgatis/rembg/releases/download/v0.0.0/isnet-general-use.onnx";
pub const SIZE: u64 = 178_648_008;
const SHA: &str = "60920e99c45464f2ba57bee2ad08c919a52bbf852739e96947fbb4358c0d964a";

pub fn file(folder: &Path) -> PathBuf { folder.join("sharper-tracing.onnx") }
/// It is there, and whole as far as its size says.
pub fn have(folder: &Path) -> bool { std::fs::metadata(file(folder)).is_ok_and(|m| m.len() == SIZE) }
/// The very file that was meant, byte for byte.
pub fn right(data: &[u8]) -> bool { Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect::<String>() == SHA }

/// A download under way.
#[derive(Clone, Default)]
pub struct Fetch { pub got: Arc<AtomicU64>, pub stop: Arc<AtomicBool> }
/// Fetches it with the curl that comes with Windows. False if it was stopped.
pub fn fetch(folder: &Path, f: &Fetch) -> Result<bool, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("There is nowhere to keep it: {e}"))?;
    let part = folder.join("sharper-tracing.part");
    let curl = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()).join("System32\\curl.exe");
    let mut c = Command::new(curl);
    c.args(["-q", "--fail", "--location", "--proto", "=https", "--proto-redir", "=https", "--silent", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "60", "--output"])
        .arg(&part).arg(FROM).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let mut run = c.spawn().map_err(|e| format!("The download could not start: {e}"))?;
    let end = loop {
        if f.stop.load(Relaxed) { let _ = run.kill(); let _ = run.wait(); let _ = std::fs::remove_file(&part); return Ok(false); }
        if let Some(s) = run.try_wait().map_err(|e| format!("The download failed: {e}"))? { break s; }
        f.got.store(std::fs::metadata(&part).map_or(0, |m| m.len()), Relaxed);
        std::thread::sleep(Duration::from_millis(150));
    };
    let done = if !end.success() { Err("The download failed. Check your internet connection and try again.".to_string()) } else {
        std::fs::read(&part).map_err(|e| format!("The download could not be read: {e}"))
            .and_then(|d| if right(&d) { Ok(()) } else { Err("What was downloaded is not the file it should be, so it was thrown away.".into()) })
            .and_then(|_| std::fs::rename(&part, file(folder)).map_err(|e| format!("The download could not be kept: {e}")))
    };
    if done.is_err() { let _ = std::fs::remove_file(&part); }
    done.map(|_| true)
}
