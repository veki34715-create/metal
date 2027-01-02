// A soft double pulse. Generate only when a save completes, outside the capture loop.
use super::*;

fn chime() -> Vec<u8> {
    const RATE: u32 = 24000;
    let samples = RATE / 2;
    let mut wav = Vec::with_capacity((44 + samples * 2) as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + samples * 2).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend((samples * 2).to_le_bytes());
    for i in 0..samples {
        let t = i as f32 / RATE as f32;
        let mut v = 0.;
        for (start, freq) in [(0., 740.), (0.083, 1110.)] {
            let age = t - start;
            if age >= 0. {
                let phase = std::f32::consts::TAU * freq * age;
                v += (phase.sin() + 0.13 * (2.01 * phase).sin())
                    * (age * 250.).min(1.)
                    * (-14. * age).exp();
            }
        }
        wav.extend(((v * 14000.) as i16).to_le_bytes());
    }
    wav
}

pub fn saved(app: &App, video: bool) {
    if !app.config().alerts {
        return;
    }
    let label = if video { "Clip saved" } else { "Media saved" };
    thread::spawn(move || {
        let wav = chime();
        #[cfg(windows)]
        {
            #[link(name = "winmm")]
            unsafe extern "system" {
                fn PlaySoundW(data: *const u8, module: usize, flags: u32) -> i32;
            }
            // SND_MEMORY | SND_NODEFAULT. Keep the samples alive through playback.
            thread::spawn(move || unsafe { PlaySoundW(wav.as_ptr(), 0, 6) });
            toast(label);
        }
        #[cfg(target_os = "linux")]
        {
            let _ = command("notify-send")
                .args([
                    "-a",
                    "Metal Replay",
                    "-t",
                    "2600",
                    "-h",
                    "boolean:suppress-sound:true",
                    label,
                    "Available in your Metal library",
                ])
                .status();
            for player in ["paplay", "aplay", "ffplay"] {
                let mut cmd = command(player);
                if player == "ffplay" {
                    cmd.args(["-autoexit", "-nodisp", "-loglevel", "error", "-i", "-"]);
                }
                if let Ok(mut child) = cmd.stdin(Stdio::piped()).stderr(Stdio::null()).spawn() {
                    if let Some(mut input) = child.stdin.take() {
                        let _ = input.write_all(&wav);
                    }
                    if child.wait().is_ok_and(|s| s.success()) {
                        break;
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = command("osascript")
                .args([
                    "-e",
                    "on run argv",
                    "-e",
                    "display notification (item 1 of argv) with title \"Metal Replay\"",
                    "-e",
                    "end run",
                    "--",
                    label,
                ])
                .status();
            let path = env::temp_dir().join(format!("metal-{}.wav", id()));
            if let Ok(mut file) = File::create_new(&path) {
                if file.write_all(&wav).is_ok() {
                    let _ = command("afplay").arg(&path).status();
                }
                let _ = fs::remove_file(path);
            }
        }
    });
}

#[cfg(windows)]
fn toast(label: &str) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    // A non-activating layered window passes mouse clicks to the game.
    unsafe {
        let mut area = RECT::default();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0 {
            return;
        }
        let win = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
            windows_sys::w!("STATIC"),
            null(),
            WS_POPUP,
            area.right - 308,
            area.top + 24,
            284,
            72,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        if win.is_null() {
            return;
        }
        SetWindowRgn(win, CreateRoundRectRgn(0, 0, 285, 73, 24, 24), 0);
        SetLayeredWindowAttributes(win, 0, 255, LWA_ALPHA);
        ShowWindow(win, SW_SHOWNOACTIVATE);
        UpdateWindow(win);
        let dc = GetDC(win);
        if !dc.is_null() {
            let bg = CreateSolidBrush(0x221d19);
            FillRect(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: 284,
                    bottom: 72,
                },
                bg,
            );
            DeleteObject(bg);
            SetBkMode(dc, TRANSPARENT as i32);
            for (text, size, x, y, color) in [
                ("✓", 26, 20, 20, 0x68f5bf),
                (label, 20, 60, 12, 0xfaf8f6),
                ("Available in your library", 15, 60, 39, 0xc0b4aa),
            ] {
                let face = CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    windows_sys::w!("Segoe UI"),
                );
                let prev = SelectObject(dc, face);
                SetTextColor(dc, color);
                let wide: Vec<_> = text.encode_utf16().collect();
                TextOutW(dc, x, y, wide.as_ptr(), wide.len() as i32);
                SelectObject(dc, prev);
                DeleteObject(face);
            }
            ReleaseDC(win, dc);
        }
        thread::sleep(Duration::from_millis(2200));
        for alpha in (0..15).rev() {
            SetLayeredWindowAttributes(win, 0, alpha * 17, LWA_ALPHA);
            thread::sleep(Duration::from_millis(12));
        }
        DestroyWindow(win);
    }
}

#[test]
fn valid_chime() {
    let bytes = chime();
    assert_eq!(bytes.len(), 24044);
    assert_eq!(&bytes[8..12], b"WAVE");
    assert!(bytes[44..].iter().any(|&v| v != 0));
}
