// One reusable scaled frame and one JPEG. The ring lives on disk, never in RAM.
use super::*;
#[cfg(target_os = "linux")]
#[path = "x11.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "quartz.rs"]
mod platform;
#[cfg(windows)]
use crate::native as platform;

pub fn video(dir: &Path, c: &Settings, stop: &AtomicBool, start: Instant) -> Result<()> {
    let mut surface = platform::Surface::new(c)?;
    let (w, h) = surface.size();
    ensure!(w > 0 && h > 0 && h <= 8192, "Unsupported screen size");
    let mut pixels = vec![0u8; w * h * 4];
    let mut jpeg = Vec::with_capacity(w * h / 4);
    let fps = c.fps as u64;
    let mut i = 0u64;
    while !stop.load(Ordering::Acquire) {
        let mut file =
            std::io::BufWriter::new(File::create(dir.join(format!("{}.mjpg", i / fps)))?);
        for _ in 0..fps {
            let due = Duration::from_secs_f64(i as f64 / fps as f64);
            thread::sleep(due.saturating_sub(start.elapsed()));
            if jpeg.is_empty() || start.elapsed() < due + Duration::from_secs_f64(1. / fps as f64) {
                surface.read(&mut pixels)?;
                jpeg.clear();
                jpeg_encoder::Encoder::new(&mut jpeg, 78).encode(
                    &pixels,
                    w as u16,
                    h as u16,
                    jpeg_encoder::ColorType::Bgra,
                )?;
            }
            file.write_all(&jpeg)?;
            i += 1;
        }
        file.flush()?;
    }
    Ok(())
}
#[cfg(target_os = "linux")]
pub use platform::init;
