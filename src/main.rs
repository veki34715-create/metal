#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[cfg(any(windows, test))]
mod bundle;
mod capture;
mod cloud;
mod controls;
mod desktop;
mod feedback;
mod hotkey;
mod ipc;
mod lean;
mod media;
#[cfg(windows)]
mod native;
mod setup;
#[cfg(windows)]
mod tray;
mod web;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    api: bool,
    mode: String,
    seconds: u64,
    session: bool,
    games: String,
    monitor: u32,
    fps: u32,
    width: u32,
    encoder: String,
    audio: String,
    cloud: String,
    key: String,
    auto_upload: bool,
    hotkey: u8,
    alerts: bool,
    profiles: String,
    webhook: String,
    login: bool,
    reserve_mb: u64,
    window: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self{api:false,hotkey:8,alerts:true,profiles:String::new(),webhook:String::new(),login:false,reserve_mb:512,window:String::new(), mode:"games".into(),seconds:30,session:false,games:"cs2,valorant-win64-shipping,rocketleague,fortniteclient-win64-shipping,r5apex,overwatch,gta5,gta5_enhanced,league of legends,dota2,eldenring,deadlock,helldivers2,marvel-win64-shipping,bf2042,tslgame,cyberpunk2077,rustclient,robloxplayerbeta,minecraft.windows".into(),
 monitor:0,fps:24,width:854,encoder:"lean".into(),
 audio:if cfg!(windows){"system"}else{""}.into(),cloud:String::new(),key:String::new(),auto_upload:false}
    }
}
impl Settings {
    fn validate(&self) -> Result<()> {
        ensure!((1..=12).contains(&self.hotkey), "Choose F1 through F12");
        ensure!(
            (512..=1000000).contains(&self.reserve_mb),
            "Reserve 512 to 1,000,000 MB"
        );
        self.clone().profile("")?;
        ensure!(
            self.webhook.is_empty()
                || self
                    .webhook
                    .starts_with("https://discord.com/api/webhooks/"),
            "Invalid Discord webhook"
        );
        ensure!(
            self.window.is_empty() || cfg!(windows),
            "Window capture requires Windows"
        );
        ensure!(
            (15..=1200).contains(&self.seconds)
                && (10..=120).contains(&self.fps)
                && (320..=3840).contains(&self.width)
                && self.width.is_multiple_of(2),
            "Invalid duration, frame rate or width"
        );
        ensure!(
            matches!(
                self.encoder.as_str(),
                "auto" | "libx264" | "h264_nvenc" | "h264_amf" | "h264_qsv" | "h264_videotoolbox"
            ) || self.encoder == "lean",
            "Unavailable encoder"
        );
        ensure!(
            matches!(self.mode.as_str(), "manual" | "games" | "desktop"),
            "Invalid mode"
        );
        ensure!(
            cfg!(windows) || self.encoder != "lean" || self.tracks().is_empty(),
            "Use Auto or a video encoder for audio on Linux and macOS"
        );
        ensure!(self.tracks().len() <= 8, "Choose at most 8 audio tracks");
        ensure!(
            self.cloud.is_empty()
                || self.cloud.starts_with("https://")
                || self.cloud.starts_with("http://127.0.0.1:"),
            "Use an HTTPS cloud URL"
        );
        Ok(())
    }
    fn tracks(&self) -> Vec<String> {
        self.audio
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }
}
fn id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("system random");
    format!("{:032x}", u128::from_be_bytes(bytes))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn command(name: &str) -> Command {
    let mut c = Command::new(if matches!(name, "ffmpeg" | "ffprobe") {
        #[cfg(windows)]
        let private = bundle::tools()
            .ok()
            .map(|dir| dir.join(format!("{name}.exe")))
            .filter(|p| p.is_file());
        #[cfg(not(windows))]
        let private: Option<PathBuf> = None;
        private
            .or_else(|| {
                env::current_exe()
                    .ok()
                    .and_then(|p| {
                        p.parent()
                            .map(|d| d.join(format!("{name}{}", env::consts::EXE_SUFFIX)))
                    })
                    .filter(|p| p.is_file())
            })
            .or_else(|| {
                if cfg!(target_os = "macos") {
                    ["/opt/homebrew/bin", "/usr/local/bin"]
                        .iter()
                        .map(|d| Path::new(d).join(name))
                        .find(|p| p.is_file())
                } else {
                    None
                }
            })
            .or_else(|| {
                if cfg!(windows) {
                    env::var_os("LOCALAPPDATA")
                        .map(|d| {
                            PathBuf::from(d)
                                .join("Microsoft/WinGet/Links")
                                .join(format!("{name}.exe"))
                        })
                        .filter(|p| p.is_file())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| PathBuf::from(name))
    } else {
        PathBuf::from(name)
    });
    c.env_remove("METAL_SECRET");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
fn save(path: impl AsRef<Path>, v: &impl Serialize) -> Result<()> {
    let path = path.as_ref();
    let tmp = path.with_extension(id());
    fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn load<T: serde::de::DeserializeOwned>(p: impl AsRef<Path>) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
fn open(path: &str) -> Result<()> {
    #[cfg(windows)]
    let mut c = {
        let mut cmd = command("rundll32.exe");
        cmd.arg("url.dll,FileProtocolHandler");
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut c = command("open");
    #[cfg(target_os = "linux")]
    let mut c = command("xdg-open");
    c.arg(path).spawn()?;
    Ok(())
}
#[derive(Default)]
struct Status {
    paused: bool,
    message: String,
    recording: bool,
    game: String,
    seconds: u64,
    jobs: usize,
    hotkey: bool,
    warnings: String,
    bookmarks: Vec<Value>,
}
#[derive(Clone)]
struct App {
    settings: Arc<Mutex<Settings>>,
    status: Arc<Mutex<Status>>,
    token: String,
    integration_token: String,
    quit: Arc<AtomicBool>,
    tx: std::sync::mpsc::Sender<capture::Action>,
    render: Arc<Mutex<()>>,
    library: Arc<Mutex<()>>,
}
impl App {
    fn say(&self, msg: impl ToString) {
        self.status.lock().unwrap().message = msg.to_string();
    }
    fn config(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }
    fn job(&self, task: impl FnOnce(&App) -> Result<String> + Send + 'static) {
        let app = self.clone();
        self.status.lock().unwrap().jobs += 1;
        thread::spawn(move || {
            let result = task(&app).unwrap_or_else(|e| {
                controls::notify(&app, "Operation failed. Open Metal for details.");
                format!("{e:#}")
            });
            let mut s = app.status.lock().unwrap();
            s.jobs -= 1;
            s.message = result;
        });
    }
}
fn exclusive(name: &str) -> Result<Option<File>> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(name)?;
    match fs2::FileExt::try_lock_exclusive(&file) {
        Ok(()) => Ok(Some(file)),
        Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn run() -> Result<()> {
    #[cfg(target_os = "linux")]
    lean::init();
    #[cfg(any(windows, target_os = "macos"))]
    if env::current_exe()?
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.starts_with("MetalSetup"))
    {
        return setup::install();
    }
    let arg = env::args().nth(1).unwrap_or_default();
    let dir = env::var_os("METAL_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(
                env::var_os(if cfg!(windows) {
                    "LOCALAPPDATA"
                } else {
                    "HOME"
                })
                .unwrap(),
            )
            .join(if cfg!(windows) { "Metal" } else { ".metal" })
        });
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    env::set_current_dir(&dir)?;
    if arg == "cloud" {
        ensure!(
            env::var_os("METAL_HOME").is_some(),
            "Use a separate METAL_HOME for your cloud server"
        );
        return cloud::serve();
    }
    for p in ["library", "buffer", "jobs"] {
        fs::create_dir_all(p)?;
    }
    if arg.is_empty() || arg == "desktop" {
        return desktop::launch();
    }
    ensure!(
        matches!(
            arg.as_str(),
            "background" | "api" | "start" | "clip" | "stop" | "screenshot" | "quit" | "status"
        ),
        "Unknown Metal command"
    );
    let Some(_lock) = exclusive("instance.lock")? else {
        if arg == "background" {
            return Ok(());
        }
        ensure!(arg != "api", "Quit Metal before starting in API mode");
        let state = ipc::call(json!({"cmd":if arg=="status"{"state"}else{&arg}}))?;
        if arg == "status" {
            println!(
                "Recording: {} · {} seconds",
                state["recording"], state["seconds"]
            );
        }
        return Ok(());
    };
    ensure!(
        matches!(arg.as_str(), "background" | "start" | "api"),
        "Metal is not running"
    );
    #[cfg(windows)]
    if env::var_os("METAL_UNCAPPED").is_none() && !native::budget() {
        eprintln!("Working set limit unavailable");
    }
    let addr = env::var("METAL_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(17848);
    let base = format!("http://127.0.0.1:{addr}");
    let settings: Settings = if Path::new("settings.json").exists() {
        load("settings.json")?
    } else {
        Settings::default()
    };
    settings.validate()?;
    let server = if settings.api || arg == "api" {
        Some(
            tiny_http::Server::http(format!("127.0.0.1:{addr}"))
                .map_err(|e| anyhow::anyhow!("{e}"))?,
        )
    } else {
        None
    };
    let token = if Path::new("token").exists() {
        fs::read_to_string("token")?
    } else {
        let t = id();
        fs::write("token", &t)?;
        t
    };
    ensure!(token.len() == 32, "Invalid token file");
    let integration_token = if Path::new("game-token").exists() {
        fs::read_to_string("game-token")?
    } else {
        let t = id();
        fs::write("game-token", &t)?;
        t
    };
    ensure!(media::valid(&integration_token), "Invalid game token");
    let (tx, rx) = std::sync::mpsc::channel();
    let app = App {
        settings: Arc::new(Mutex::new(settings)),
        status: Default::default(),
        token: token.clone(),
        integration_token,
        tx,
        quit: Default::default(),
        render: Default::default(),
        library: Default::default(),
    };
    ipc::serve(app.clone(), base.clone())?;
    #[cfg(windows)]
    let tray = tray::launch(app.clone());
    if let Some(server) = server {
        let worker = app.clone();
        thread::spawn(move || web::serve(server, worker, base));
    }
    if arg == "start" {
        app.tx.send(capture::Action::Start)?;
    }
    capture::engine(app.clone(), rx);
    #[cfg(windows)]
    let _ = tray.join();
    while app.status.lock().unwrap().jobs > 0 {
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        #[cfg(target_os = "macos")]
        setup::confirm(&format!("{e:#}"));
        eprintln!("{e:#}");
        let _ = fs::write("metal-error.log", format!("{e:#}"));
        #[cfg(windows)]
        if env::args().nth(1).as_deref() == Some("--verify-bundle") {
            std::process::exit(1);
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            let msg: Vec<u16> = format!("{e:#}\0").encode_utf16().collect();
            MessageBoxW(
                std::ptr::null_mut(),
                msg.as_ptr(),
                windows_sys::w!("Metal"),
                MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}
