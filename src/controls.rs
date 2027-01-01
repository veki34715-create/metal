use super::*;

pub const PRESETS: [(&str, u32, u32, &str); 6] = [
    ("Lean", 854, 24, "lean"),
    ("Performance", 1280, 30, "auto"),
    ("Balanced", 1920, 60, "auto"),
    ("Competitive", 1920, 120, "auto"),
    ("Quality", 2560, 60, "auto"),
    ("Ultra", 3840, 60, "auto"),
];

impl Settings {
    pub fn profile(&mut self, game: &str) -> Result<()> {
        for line in self.profiles.lines().filter(|l| !l.trim().is_empty()) {
            let (name, preset) = line
                .split_once('=')
                .context("Use game = preset on each line")?;
            let (_, w, fps, encoder) = PRESETS
                .iter()
                .find(|p| p.0.eq_ignore_ascii_case(preset.trim()))
                .context("Unknown game preset")?;
            ensure!(!name.trim().is_empty(), "Missing game name");
            if name.trim().eq_ignore_ascii_case(game) {
                self.width = *w;
                self.fps = *fps;
                self.encoder = (*encoder).into();
            }
        }
        Ok(())
    }
    pub fn resolve(&mut self) {
        if self.encoder != "auto" {
            return;
        }
        let options: &[&str] = if cfg!(target_os = "macos") {
            &["h264_videotoolbox"]
        } else {
            &["h264_nvenc", "h264_qsv", "h264_amf"]
        };
        for encoder in options {
            if command("ffmpeg")
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=size=640x480",
                    "-frames:v",
                    "1",
                    "-c:v",
                    encoder,
                    "-f",
                    "null",
                    "-",
                ])
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
            {
                self.encoder = encoder.to_string();
                return;
            }
        }
        self.encoder = "libx264".into();
    }
}

pub fn notify(app: &App, message: &str) {
    if !app.config().alerts {
        return;
    }
    let msg = message.to_string();
    thread::spawn(move || {
        #[cfg(target_os = "linux")]
        {
            let _ = command("notify-send")
                .args(["-t", "2400", "Metal", &msg])
                .status();
            let _ = command("canberra-gtk-play")
                .args(["-i", "complete"])
                .status();
        }
        #[cfg(target_os = "macos")]
        let _ = command("osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "display notification (item 1 of argv) with title \"Metal\" sound name \"Glass\"",
                "-e",
                "end run",
                "--",
                &msg,
            ])
            .status();
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            let text: Vec<u16> = format!("  Metal   •   {msg}\0").encode_utf16().collect();
            let win = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                windows_sys::w!("STATIC"),
                text.as_ptr(),
                WS_POPUP | WS_VISIBLE | 0x200,
                24,
                24,
                320,
                44,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            #[link(name = "user32")]
            unsafe extern "system" {
                fn MessageBeep(kind: u32) -> i32;
            }
            MessageBeep(0x40);
            thread::sleep(Duration::from_millis(1700));
            if !win.is_null() {
                DestroyWindow(win);
            }
        }
    });
}

pub fn login(enabled: bool) -> Result<()> {
    let exe = env::current_exe()?.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let mut cmd = command("reg.exe");
        if enabled {
            cmd.args([
                "add",
                key,
                "/v",
                "MetalReplay",
                "/t",
                "REG_SZ",
                "/d",
                &format!("\"{exe}\" background"),
                "/f",
            ]);
        } else {
            cmd.args(["delete", key, "/v", "MetalReplay", "/f"]);
        }
        ensure!(cmd.status()?.success(), "Could not update login settings");
    }
    #[cfg(unix)]
    {
        let home = PathBuf::from(env::var_os("HOME").context("Missing home folder")?);
        #[cfg(target_os = "linux")]
        let (file, body) = {
            ensure!(
                !exe.contains(['\n', '\r', '"', '`', '$', '\\', '%']),
                "Unsupported shortcut path"
            );
            (
                env::var_os("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .unwrap_or(home.join(".config"))
                    .join("autostart/metal-replay.desktop"),
                format!(
                    "[Desktop Entry]\nType=Application\nName=Metal Replay\nExec=\"{exe}\" background\n"
                ),
            )
        };
        #[cfg(target_os = "macos")]
        let (file, body) = (
            home.join("Library/LaunchAgents/io.github.metal-replay.plist"),
            format!(
                r#"<plist version="1.0"><dict><key>Label</key><string>io.github.metal-replay</string><key>ProgramArguments</key><array><string>{}</string><string>background</string></array><key>RunAtLoad</key><true/></dict></plist>"#,
                exe.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            ),
        );
        if enabled {
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(file, body)?;
        } else if file.exists() {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

pub fn discord(app: &App, key: &str) -> Result<String> {
    let url = app.config().webhook;
    ensure!(
        url.starts_with("https://discord.com/api/webhooks/"),
        "Set a Discord webhook in Cloud"
    );
    let clip = media::get(key)?;
    ensure!(clip.kind == "video", "Select a video");
    let file = File::open(clip.path())?;
    let boundary = id();
    let prefix = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"Metal.mp4\"\r\nContent-Type: video/mp4\r\n\r\n"
    );
    let suffix = format!("\r\n--{boundary}--\r\n");
    let size = file.metadata()?.len() + (prefix.len() + suffix.len()) as u64;
    let mut body = prefix.as_bytes().chain(file).chain(suffix.as_bytes());
    ureq::post(&url)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("Content-Length", size.to_string())
        .send(ureq::SendBody::from_reader(&mut body))
        .map_err(|_| {
            anyhow::anyhow!("Discord rejected the upload. Check the webhook and file size.")
        })?;
    Ok("Sent to Discord".into())
}
