use super::*;
use std::ptr::null_mut;
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Diagnostics::ToolHelp::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub fn processes() -> Vec<(String, u32)> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut rows = Vec::new();
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let len = entry
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            rows.push((
                name.trim_end_matches(".exe").to_owned(),
                entry.th32ProcessID,
                entry.th32ParentProcessID,
            ));
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
        rows.iter()
            .filter(|(name, _, parent)| !rows.iter().any(|(n, p, _)| p == parent && n == name))
            .map(|(n, p, _)| (n.clone(), *p))
            .collect()
    }
}
pub fn budget() -> bool {
    use windows_sys::Win32::System::{Memory::*, Threading::GetCurrentProcess};
    unsafe {
        SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            1_500_000,
            15_000_000,
            QUOTA_LIMITS_HARDWS_MAX_ENABLE,
        ) != 0
    }
}
pub fn register() -> bool {
    unsafe { RegisterHotKey(null_mut(), 1, MOD_NOREPEAT, VK_F8.into()) != 0 }
}
pub fn pressed() -> bool {
    unsafe {
        let mut msg = std::mem::zeroed();
        PeekMessageW(&mut msg, null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) != 0
    }
}

unsafe extern "system" fn monitor(_: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> i32 {
    unsafe { (*(data as *mut Vec<RECT>)).push(*r) };
    1
}
pub fn screens() -> Vec<RECT> {
    let mut screens: Vec<RECT> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null_mut(),
            Some(monitor),
            &mut screens as *mut _ as isize,
        );
    }
    screens.sort_by_key(|r| (r.left != 0 || r.top != 0, r.left, r.top));
    screens
}
struct Surface {
    screen: HDC,
    dc: HDC,
    image: HBITMAP,
    previous: HGDIOBJ,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.image);
            DeleteDC(self.dc);
            ReleaseDC(null_mut(), self.screen);
        }
    }
}
pub fn video(dir: &Path, c: &Settings, stop: &AtomicBool, start: Instant) -> Result<()> {
    let r = *screens()
        .get(c.monitor as usize)
        .context("Monitor unavailable")?;
    let (sw, sh) = (r.right - r.left, r.bottom - r.top);
    let w = c.width as i32;
    let h = (w * sh / sw) & !1;
    ensure!(h > 0 && h <= 8192, "Unsupported display shape");
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    // Scale in a display-compatible bitmap before reading just the reduced frame.
    let surface = unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);

        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let image = CreateCompatibleBitmap(screen, w, h);
        let previous = SelectObject(dc, image);
        SetStretchBltMode(dc, COLORONCOLOR);
        Surface {
            screen,
            dc,
            image,
            previous,
        }
    };
    ensure!(
        !surface.image.is_null() && !surface.dc.is_null(),
        "Cannot allocate display surface"
    );
    let mut jpeg = Vec::with_capacity((w * h / 4) as usize);
    let mut i = 0u64;
    let fps = c.fps as u64;
    while !stop.load(Ordering::Acquire) {
        let mut file =
            std::io::BufWriter::new(File::create(dir.join(format!("{}.mjpg", i / fps)))?);
        for _ in 0..fps {
            let due = Duration::from_secs_f64(i as f64 / fps as f64);
            thread::sleep(due.saturating_sub(start.elapsed()));
            if jpeg.is_empty() || start.elapsed() < due + Duration::from_secs_f64(1. / fps as f64) {
                unsafe {
                    ensure!(
                        StretchBlt(
                            surface.dc,
                            0,
                            0,
                            w,
                            h,
                            surface.screen,
                            r.left,
                            r.top,
                            sw,
                            sh,
                            SRCCOPY
                        ) != 0,
                        "Display capture interrupted"
                    );
                    SelectObject(surface.dc, surface.previous);
                    let lines = GetDIBits(
                        surface.dc,
                        surface.image,
                        0,
                        h as u32,
                        pixels.as_mut_ptr().cast(),
                        &mut info,
                        DIB_RGB_COLORS,
                    );
                    SelectObject(surface.dc, surface.image);
                    ensure!(lines == h, "Incomplete screen read");
                    let frame = &pixels;
                    jpeg.clear();
                    jpeg_encoder::Encoder::new(&mut jpeg, 76).encode(
                        frame,
                        w as u16,
                        h as u16,
                        jpeg_encoder::ColorType::Bgra,
                    )?;
                }
            }
            file.write_all(&jpeg)?;
            i += 1;
        }
        file.flush()?;
    }
    Ok(())
}

pub fn audio(
    dir: &Path,
    index: usize,
    name: &str,
    game: &str,
    stop: &AtomicBool,
    start: Instant,
) -> Result<()> {
    windows_core::init_mta()?;
    let mut client = match name {
        "system" | "mic" => DeviceEnumerator::new()?
            .get_default_device(if name == "mic" {
                Direction::Capture
            } else {
                Direction::Render
            })?
            .get_iaudioclient()?,
        _ => {
            let target = if name == "game" { game } else { name }.to_lowercase();
            let pid = processes()
                .into_iter()
                .find(|(n, _)| n == target.trim_end_matches(".exe"))
                .context("Start the application before recording")?
                .1;
            AudioClient::new_application_loopback_client(pid, true).join()?
        }
    };
    let format = WaveFormat::new(16, 16, SampleType::Int, 48000, 2, None);
    client.initialize_client(
        &format,
        Direction::Capture,
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 1_000_000,
        },
        None,
    )?;
    let event = client.set_get_eventhandle()?;
    let input = client.get_audiocaptureclient()?;
    client.start_stream()?;
    let mut packet = [0u8; 65536];
    let mut second = 0u64;
    // Synchronize silent devices to wall time. WASAPI can stop sending packets during silence.
    while !stop.load(Ordering::Acquire) {
        let mut out = File::create(dir.join(format!("{second}.{index}.pcm")))?;
        let mut written = 0;
        while !stop.load(Ordering::Acquire) && start.elapsed().as_secs() <= second {
            let _ = event.wait_for_event(20);
            while input.get_next_packet_size()?.unwrap_or(0) > 0 {
                let (frames, _) = input.read_from_device(&mut packet)?;
                if frames == 0 {
                    break;
                }
                let elapsed = start.elapsed().saturating_sub(Duration::from_secs(second));
                let pos =
                    ((elapsed.as_secs_f64() * 48000.) as usize).saturating_sub(frames as usize) * 4;
                if pos > written + 9600 && pos < 192000 {
                    use std::io::{Seek, SeekFrom};
                    out.seek(SeekFrom::Start(pos as u64))?;
                    written = pos;
                }
                let bytes = (frames as usize * 4).min(192000 - written);
                out.write_all(&packet[..bytes])?;
                written += bytes;
            }
        }
        out.set_len(192000)?;
        second += 1;
    }
    client.stop_stream()?;
    Ok(())
}
