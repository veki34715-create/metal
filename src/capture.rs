use super::*;
use std::sync::mpsc::Receiver;
pub enum Action {
    Start,
    Stop,
    Event(String, u64, u64, bool),
    Refresh,
    Screenshot,
    Quit,
}
#[cfg(not(windows))]
fn processes() -> Vec<(String, u32)> {
    let Ok(out) = command("ps")
        .args(["-A", "-o", "state=", "-o", "comm="])
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let (state, line) = line.trim().split_once(char::is_whitespace)?;
            if state.starts_with('Z') {
                return None;
            }
            Some((
                Path::new(line.trim()).file_name()?.to_str()?.to_lowercase(),
                0,
            ))
        })
        .collect()
}
#[cfg(windows)]
use native::processes;
fn detect(c: &Settings) -> Option<String> {
    let running = processes();
    c.games
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .find(|s| !s.is_empty() && running.iter().any(|(n, _)| n == s.trim_end_matches(".exe")))
}
#[cfg(target_os = "linux")]
pub fn geometry(monitor: u32) -> Result<(usize, usize, i32, i32)> {
    let out = command("xrandr").arg("--listmonitors").output()?;
    let line = String::from_utf8_lossy(&out.stdout);
    let geometry = line
        .lines()
        .nth(monitor as usize + 1)
        .and_then(|s| s.split_whitespace().nth(2))
        .context("Select a connected X11 monitor")?;
    let mut parts = geometry.split('+');
    let mut size = parts
        .next()
        .unwrap()
        .split('x')
        .map(|n| n.split('/').next().unwrap());
    let sw: usize = size.next().context("Missing width")?.parse()?;
    let sh: usize = size.next().context("Missing height")?.parse()?;
    ensure!(
        (1..=32768).contains(&sw) && (1..=32768).contains(&sh),
        "Unsupported geometry"
    );
    Ok((
        sw,
        sh,
        parts.next().context("Missing X")?.parse()?,
        parts.next().context("Missing Y")?.parse()?,
    ))
}
fn encoded(dir: &Path, c: &Settings, stop: &AtomicBool) -> Result<()> {
    let mut cmd = command("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
    let fps = c.fps.to_string();
    #[cfg(windows)]
    {
        if !c.window.is_empty() {
            cmd.args([
                "-f",
                "gdigrab",
                "-framerate",
                &fps,
                "-i",
                &format!("title={}", c.window),
            ]);
        } else if c.encoder == "h264_nvenc" {
            cmd.args([
                "-f",
                "lavfi",
                "-i",
                &format!("ddagrab=output_idx={}:framerate={fps}", c.monitor),
            ]);
        } else {
            let r = *native::screens()
                .get(c.monitor as usize)
                .context("Monitor unavailable")?;
            cmd.args([
                "-f",
                "gdigrab",
                "-framerate",
                &fps,
                "-offset_x",
                &r.left.to_string(),
                "-offset_y",
                &r.top.to_string(),
                "-video_size",
                &format!("{}x{}", r.right - r.left, r.bottom - r.top),
                "-i",
                "desktop",
            ]);
        }
    }
    #[cfg(target_os = "linux")]
    {
        let (w, h, x, y) = geometry(c.monitor)?;
        let size = format!("{w}x{h}");
        let display = format!("{}+{x},{y}", env::var("DISPLAY")?);
        cmd.args([
            "-f",
            "x11grab",
            "-framerate",
            &fps,
            "-video_size",
            &size,
            "-i",
            &display,
        ]);
    }
    #[cfg(target_os = "macos")]
    cmd.args([
        "-f",
        "avfoundation",
        "-framerate",
        &fps,
        "-i",
        &format!("Capture screen {}:none", c.monitor),
    ]);
    #[cfg(not(windows))]
    for name in c.tracks() {
        #[cfg(target_os = "linux")]
        cmd.args(["-f", "pulse", "-i", &name]);
        #[cfg(target_os = "macos")]
        cmd.args(["-f", "avfoundation", "-i", &format!("none:{name}")]);
    }
    cmd.args(["-map", "0:v"]);
    #[cfg(not(windows))]
    for (i, name) in c.tracks().iter().enumerate() {
        cmd.args([
            "-map",
            &format!("{}:a", i + 1),
            &format!("-metadata:s:a:{i}"),
            &format!("title={name}"),
        ]);
    }
    if c.encoder == "libx264" {
        cmd.args(["-preset", "ultrafast", "-threads", "3"]);
    }
    if !(cfg!(windows) && c.encoder == "h264_nvenc" && c.window.is_empty()) {
        cmd.args(["-vf", &format!("scale={}:-2,format=yuv420p", c.width)]);
    }
    cmd.args([
        "-c:v",
        &c.encoder,
        "-b:v",
        "8M",
        "-g",
        &fps,
        "-bf",
        "0",
        "-force_key_frames",
        "expr:gte(t,n_forced*1)",
        "-c:a",
        "aac",
        "-ar",
        "48000",
        "-f",
        "segment",
        "-segment_time",
        "1",
        "-segment_format",
        "mpegts",
    ])
    .arg(dir.join("%d.ts"));
    let mut child = cmd
        .stdin(Stdio::piped())
        .stderr(File::create(dir.join("log"))?)
        .spawn()
        .context("Install FFmpeg and add it to PATH")?;
    while !stop.load(Ordering::Acquire) {
        if child.try_wait()?.is_some() {
            bail!(
                "Capture failed: {}",
                fs::read_to_string(dir.join("log"))?
                    .chars()
                    .take(500)
                    .collect::<String>()
            )
        }
        thread::sleep(Duration::from_millis(100));
    }
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(b"q\n");
    }
    for _ in 0..50 {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    child.kill()?;
    child.wait()?;
    Ok(())
}
pub fn extension(c: &Settings) -> &'static str {
    if c.encoder == "lean" { "mjpg" } else { "ts" }
}
struct Run {
    dir: PathBuf,
    config: Settings,
    start: Instant,
    game: String,
    stop: Arc<AtomicBool>,
    worker: thread::JoinHandle<Result<()>>,
    audio: Vec<thread::JoinHandle<()>>,
    first: u64,
    end: u64,
    pending: Vec<(u64, u64, String, bool)>,
    marks: Vec<Value>,
}
impl Run {
    fn begin(app: &App, game: String) -> Result<Self> {
        let dir = Path::new("buffer").join(id());
        ensure!(
            setup::dependencies(),
            "FFmpeg or FFprobe missing. Run Setup or install both tools and restart Metal."
        );
        let mut config = app.config();
        config.profile(&game)?;
        config.validate()?;
        ensure!(
            config.window.is_empty() || config.encoder != "lean",
            "Select Auto or H.264 for window capture"
        );
        config.resolve();
        ensure!(
            fs2::available_space("buffer")? >= config.reserve_mb * 1048576,
            "Low disk space"
        );
        fs::create_dir(&dir)?;
        let stop = Arc::new(AtomicBool::new(false));
        let start = Instant::now();
        #[cfg(windows)]
        let mut audio = Vec::new();
        #[cfg(not(windows))]
        let audio = Vec::new();
        #[cfg(windows)]
        for (i, name) in config.tracks().into_iter().enumerate() {
            let (dir, game, stop, app) = (dir.clone(), game.clone(), stop.clone(), app.clone());
            audio.push(thread::spawn(move || {
                if let Err(e) = native::audio(&dir, i, &name, &game, &stop, start) {
                    app.status
                        .lock()
                        .unwrap()
                        .warnings
                        .push_str(&format!("{name}: {e}. "));
                }
            }));
        }
        let worker = {
            let (dir, c, stop) = (dir.clone(), config.clone(), stop.clone());
            thread::spawn(move || {
                if c.encoder == "lean" {
                    return lean::video(&dir, &c, &stop, start);
                }
                encoded(&dir, &c, &stop)
            })
        };
        let mut s = app.status.lock().unwrap();
        s.game = game.clone();
        s.recording = true;
        s.seconds = 0;
        s.bookmarks.clear();
        s.message = format!("Recording · {} · {} fps", config.encoder, config.fps);
        Ok(Self {
            dir,
            config,
            start,
            game,
            stop,
            worker,
            audio,
            first: 0,
            end: 0,
            pending: vec![],
            marks: vec![],
        })
    }
    fn event(&mut self, app: &App, name: String, before: u64, after: u64, auto: bool) {
        let t = self.start.elapsed().as_secs_f64();
        if self.config.session {
            self.marks.push(json!({"time":t,"name":name}));
            app.status.lock().unwrap().bookmarks = self.marks.clone();
            controls::notify(app, "Bookmark added");
            app.say(format!("Bookmarked {name}"));
        } else if self.pending.len() < 32 {
            let edge = t.ceil() as u64;
            let before = if before == 0 {
                self.config.seconds
            } else {
                before.min(self.config.seconds)
            };
            self.pending
                .push((edge.saturating_sub(before), edge + after, name, auto));
            app.say("Saving replay…");
        }
    }
    fn screenshot(&self, app: &App) -> Result<()> {
        ensure!(self.end > 0, "Wait for the first complete second");
        let src = self
            .dir
            .join(format!("{}.{}", self.end - 1, extension(&self.config)));
        let temp = Path::new("jobs").join(format!("{}.{}", id(), extension(&self.config)));
        if fs::hard_link(&src, &temp).is_err() {
            fs::copy(src, &temp)?;
        }
        let game = self.game.clone();
        let fps = self.config.fps;
        app.job(move |app| {
            let _guard = app.render.lock().unwrap();
            let mut clip = media::Clip::new("Screenshot".into(), game, false, vec![]);
            clip.kind = "sticker".into();
            let result = command("ffmpeg")
                .args(["-nostdin", "-loglevel", "error", "-i"])
                .arg(&temp)
                .args([
                    "-vf",
                    &format!("select=eq(n\\,{})", fps - 1),
                    "-frames:v",
                    "1",
                    "-c:v",
                    "png",
                    "-f",
                    "image2",
                    "-update",
                    "1",
                ])
                .arg(clip.path())
                .status();
            let _ = fs::remove_file(temp);
            ensure!(
                result?.success() && clip.path().exists(),
                "Screenshot failed"
            );
            drop(_guard);
            media::publish(app, clip)
        });
        Ok(())
    }
    fn snapshot(&self, app: &App, from: u64, to: u64, title: String, auto: bool) -> Result<()> {
        let from = from.max(self.first);
        ensure!(to > from, "Wait for the first second of recording");
        let dir = Path::new("jobs").join(id());
        fs::create_dir(&dir)?;
        let ext = extension(&self.config);
        for i in from..to {
            let mut names = vec![format!("{i}.{ext}")];
            if cfg!(windows) {
                for t in 0..self.config.tracks().len() {
                    names.push(format!("{i}.{t}.pcm"));
                }
            }
            for name in names {
                let source = self.dir.join(&name);
                let dest = dir.join(&name);
                if name.ends_with("pcm") && !source.exists() {
                    File::create(dest)?.set_len(192000)?;
                    continue;
                }
                if fs::hard_link(&source, &dest).is_err() {
                    fs::copy(source, dest)?;
                }
            }
        }
        let c = self.config.clone();
        let game = self.game.clone();
        let marks = self.marks.clone();
        app.job(move |app| {
            let _guard = app.render.lock().unwrap();
            let clip = media::replay(
                &dir,
                &c,
                from..to,
                media::Clip::new(title, game, auto, marks),
            )?;
            fs::remove_dir_all(dir)?;
            drop(_guard);
            media::publish(app, clip)
        });
        Ok(())
    }
    fn tick(&mut self, app: &App, done: bool) -> Result<()> {
        let ext = extension(&self.config);
        while self
            .dir
            .join(format!("{}.{ext}", self.end + u64::from(!done)))
            .exists()
        {
            self.end += 1;
        }
        app.status.lock().unwrap().seconds = self.end;
        while let Some(i) = self
            .pending
            .iter()
            .position(|(_, to, _, _)| done || *to <= self.end)
        {
            let (from, to, name, auto) = self.pending.remove(i);
            if let Err(e) = self.snapshot(app, from, to.min(self.end), name, auto) {
                app.say(e)
            }
        }
        if self.config.session {
            return Ok(());
        }
        let limit = self
            .pending
            .iter()
            .map(|x| x.0)
            .min()
            .unwrap_or(u64::MAX)
            .min(self.end.saturating_sub(self.config.seconds + 1));
        while self.first < limit {
            let i = self.first;
            fs::remove_file(self.dir.join(format!("{i}.{ext}")))?;
            for track in 0..self.config.tracks().len() {
                let _ = fs::remove_file(self.dir.join(format!("{i}.{track}.pcm")));
            }
            self.first += 1;
        }
        Ok(())
    }
    fn finish(mut self, app: &App) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        for a in self.audio.drain(..) {
            let _ = a.join();
        }
        let result = self.worker.is_finished();
        while !self.worker.is_finished() {
            thread::sleep(Duration::from_millis(20));
        }
        self.tick(app, true)?;
        if self.config.session && self.end > 0 {
            self.snapshot(app, 0, self.end, "Session".into(), false)?;
        }
        let outcome = self
            .worker
            .join()
            .map_err(|_| anyhow::anyhow!("Capture worker failed"))?;
        fs::remove_dir_all(self.dir)?;
        if !result && outcome.is_ok() {
            app.say("Recording stopped")
        }
        outcome
    }
}
pub fn engine(app: App, rx: Receiver<Action>) {
    let mut hotkey = crate::hotkey::Shortcut::new(app.config().hotkey);
    app.status.lock().unwrap().hotkey = hotkey.is_some();
    let mut run: Option<Run> = None;
    let mut paused = false;
    let mut last_check = Instant::now() - Duration::from_secs(10);
    loop {
        let mut action = rx
            .recv_timeout(Duration::from_millis(if cfg!(windows) { 100 } else { 32 }))
            .ok();
        if action.is_none() && hotkey.as_mut().is_some_and(|k| k.pressed()) {
            action = Some(Action::Event("Replay".into(), 0, 0, false));
        }
        let previously_paused = paused;
        let quit = matches!(action, Some(Action::Quit));
        let mut stop = quit;
        let mut start = None;
        match action {
            Some(Action::Start) if run.is_none() => {
                paused = false;
                start = Some(detect(&app.config()).unwrap_or_default());
            }
            Some(Action::Stop) => {
                paused = true;
                stop = true;
            }
            Some(Action::Screenshot) => {
                if let Some(r) = &run {
                    if let Err(e) = r.screenshot(&app) {
                        app.say(e);
                    }
                } else {
                    app.say("Start recording first")
                }
            }
            Some(Action::Refresh) => {
                hotkey = crate::hotkey::Shortcut::new(app.config().hotkey);
                app.status.lock().unwrap().hotkey = hotkey.is_some();
                paused = false;
                last_check = Instant::now() - Duration::from_secs(10);
            }
            Some(Action::Event(name, b, a, auto)) => {
                if let Some(r) = run.as_mut() {
                    r.event(&app, name, b, a, auto)
                } else {
                    app.say("Start recording first")
                }
            }
            _ => {}
        }
        let check = last_check.elapsed() >= Duration::from_secs(2);
        if check {
            last_check = Instant::now();
        }
        if !paused && !stop && check {
            let c = app.config();
            if c.mode == "games" {
                let game = detect(&c);
                if let Some(r) = run.as_ref() {
                    stop = !r.game.is_empty() && game.as_ref() != Some(&r.game);
                }
                if run.is_none() || stop {
                    start = game;
                }
            } else if c.mode == "desktop" && run.is_none() {
                start = Some(String::new());
            }
        }
        if let Some(r) = run.as_mut() {
            if let Err(e) = r.tick(&app, false) {
                stop = true;
                paused = true;
                app.say(e)
            }
            if r.worker.is_finished() {
                stop = true;
                paused = true;
            }
            if (check || paused)
                && fs2::available_space(&r.dir).unwrap_or(u64::MAX) < r.config.reserve_mb * 1048576
            {
                stop = true;
                paused = true;
                app.status.lock().unwrap().warnings = "Low disk space".into();
            }
        }
        if stop && let Some(r) = run.take() {
            if let Err(e) = r.finish(&app) {
                controls::notify(&app, "Recording stopped unexpectedly");
                app.say(format!("{e:#}"))
            }
            app.status.lock().unwrap().recording = false;
        }
        if quit {
            app.quit.store(true, Ordering::Release);
            break;
        }
        if let Some(game) = start
            && !paused
        {
            app.status.lock().unwrap().warnings.clear();
            match Run::begin(&app, game) {
                Ok(r) => run = Some(r),
                Err(e) => {
                    paused = true;
                    app.say(e);
                }
            }
        }
        if paused != previously_paused {
            app.status.lock().unwrap().paused = paused;
        }
    }
}
