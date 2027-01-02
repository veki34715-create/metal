use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};
struct Metal {
    child: Child,
    dir: PathBuf,
    url: String,
    token: String,
}
impl Drop for Metal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}
impl Metal {
    fn launch() -> Self {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let dir = std::env::temp_dir().join(format!("metal-test-{}-{port}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_metal"))
            .arg("api")
            .env("METAL_HOME", &dir)
            .env("METAL_PORT", port.to_string())
            .spawn()
            .unwrap();
        let mut metal = Self {
            dir,
            child,
            url: format!("http://127.0.0.1:{port}"),
            token: String::new(),
        };
        let deadline = Instant::now() + Duration::from_secs(8);
        while metal.token.len() != 32 {
            assert!(Instant::now() < deadline, "Metal failed to start");
            thread::sleep(Duration::from_millis(50));
            metal.token = fs::read_to_string(metal.dir.join("token")).unwrap_or_default();
        }
        metal
    }
    fn api(&self, body: Value) -> Value {
        let mut response = ureq::post(format!("{}/api", self.url))
            .header("X-Metal", &self.token)
            .send(body.to_string())
            .unwrap();
        serde_json::from_reader(response.body_mut().as_reader()).unwrap()
    }
}
#[test]
fn authenticated_controls_and_settings() {
    let app = Metal::launch();
    assert!(
        ureq::post(format!("{}/api", app.url))
            .send(r#"{"cmd":"start"}"#)
            .is_err()
    );
    let mut settings = app.api(json!({"cmd":"state"}))["settings"].clone();
    settings["seconds"] = json!(1200);
    app.api(json!({"cmd":"settings","settings":settings}));
    assert_eq!(app.api(json!({"cmd":"state"}))["settings"]["seconds"], 1200);
    let err = ureq::post(format!("{}/api", app.url))
        .header("X-Metal", &app.token)
        .send(r#"{"cmd":"settings","settings":{"seconds":14}}"#);
    assert!(err.is_err());
    assert_eq!(app.api(json!({"cmd":"list"})), json!([]));
}
#[cfg(target_os = "linux")]
#[test]
#[ignore = "Run under xvfb-run with ffmpeg and xrandr installed"]
fn linux_replay() {
    let app = Metal::launch();
    app.api(json!({"cmd":"start"}));
    thread::sleep(Duration::from_secs(6));
    app.api(json!({"cmd":"screenshot"}));
    app.api(json!({"cmd":"event","name":"Goal","before":3}));
    thread::sleep(Duration::from_secs(3));
    app.api(json!({"cmd":"stop"}));
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let state = app.api(json!({"cmd":"state"}));
        if state["jobs"] == 0 && state["recording"] == false {
            let list = app.api(json!({"cmd":"list"}));
            let clips = list.as_array().unwrap();
            assert!(clips.iter().any(|c| c["name"] == "Screenshot"), "{state}");
            let clip = clips.iter().find(|c| c["kind"] == "video").unwrap();
            assert_eq!(clip["name"], "Goal", "{state}");
            assert!(clip["duration"].as_f64().unwrap() >= 2.);
            break;
        }
        assert!(Instant::now() < deadline, "{state}");
        thread::sleep(Duration::from_millis(300));
    }
}

#[test]
fn profiles_and_shortcuts() {
    let app = Metal::launch();
    let mut settings = app.api(json!({"cmd":"state"}))["settings"].clone();
    settings["hotkey"] = json!(7);
    settings["profiles"] = json!("cs2 = Competitive\ndota2 = Balanced");
    app.api(json!({"cmd":"settings","settings":settings}));
    assert_eq!(app.api(json!({"cmd":"state"}))["settings"]["hotkey"], 7);
    for invalid in [
        json!({"hotkey":0}),
        json!({"hotkey":13}),
        json!({"reserve_mb":2}),
        json!({"profiles":"foo = bad"}),
        json!({"webhook":"http://example.org"}),
    ] {
        assert!(
            ureq::post(format!("{}/api", app.url))
                .header("X-Metal", &app.token)
                .send(json!({"cmd":"settings","settings":invalid}).to_string())
                .is_err()
        );
    }
}

#[cfg(all(target_os = "linux", not(debug_assertions)))]
#[test]
#[ignore = "Run in release mode under an Xorg server with a 1080p screen"]
fn lean_budget() {
    fn rss(pid: u32) -> u64 {
        let dir = format!("/proc/{pid}");
        let bytes = fs::read_to_string(format!("{dir}/status")).unwrap_or_default();
        let own = bytes
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .and_then(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
            .unwrap_or_default()
            * 1024;
        let mut total = own;
        if let Ok(tasks) = fs::read_dir(format!("{dir}/task")) {
            for task in tasks.flatten() {
                for child in fs::read_to_string(task.path().join("children"))
                    .unwrap_or_default()
                    .split_whitespace()
                {
                    total += rss(child.parse().unwrap());
                }
            }
        }
        total
    }
    let app = Metal::launch();
    let pid = app.child.id();
    let idle = rss(pid);
    app.api(json!({"cmd":"start"}));
    let mut peak = 0;
    for _ in 0..350 {
        thread::sleep(Duration::from_millis(100));
        peak = peak.max(rss(pid));
    }
    let state = app.api(json!({"cmd":"state"}));
    eprintln!(
        "Standby {idle} bytes, peak sampled RSS including children {peak} bytes, {} seconds",
        state["seconds"]
    );
    assert!(state["seconds"].as_u64().unwrap() >= 31, "{state}");
    assert!(peak > 0 && peak < 20_000_000);
    let dir = fs::read_dir(app.dir.join("buffer"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(fs::read_dir(dir).unwrap().count() <= 34);
    app.api(json!({"cmd":"stop"}));
    app.api(json!({"cmd":"quit"}));
}

#[test]
fn game_integrations() {
    let app = Metal::launch();
    let game_token = fs::read_to_string(app.dir.join("game-token")).unwrap();
    for game in ["cs2", "dota2"] {
        let config = app.api(json!({"cmd":"integration","game":game}));
        let body = config["config"].as_str().unwrap();
        assert!(
            body.contains(&format!("{}/{game}", app.url))
                && body.contains(&game_token)
                && !body.contains(&app.token)
        );
        let url = format!("{}/{game}", app.url);
        assert!(ureq::post(&url).send("{}").is_err());
        assert!(ureq::post(&url).send(json!({"auth":{"token":game_token},"player":{"kills":1},"previously":{"player":{"kills":0}}}).to_string()).is_ok());
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "Requires FFmpeg"]
fn medal_import() {
    let app = Metal::launch();
    let source = app.dir.join("original.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=128x72",
                "-t",
                "1",
                "-c:v",
                "libx264"
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    for expected in ["Imported from Medal", "Duplicate skipped"] {
        let mut reply = ureq::post(format!("{}/import", app.url))
            .header("X-Metal", &app.token)
            .header("X-Medal", "1")
            .header("X-Name", "54657374")
            .header("X-Modified", "1700000000")
            .send(fs::File::open(&source).unwrap())
            .unwrap();
        assert!(
            reply
                .body_mut()
                .read_to_string()
                .unwrap()
                .contains(expected)
        );
    }
    let clips = app.api(json!({"cmd":"list"}));
    assert_eq!(clips.as_array().unwrap().len(), 1);
    assert_eq!(clips[0]["created"], 1700000000);
    assert_eq!(clips[0]["name"], "Test");
    let file = app
        .dir
        .join("library")
        .join(format!("{}.mp4", clips[0]["id"].as_str().unwrap()));
    assert_eq!(fs::read(file).unwrap(), fs::read(source).unwrap());
}

#[test]
fn desktop_control_without_http() {
    // Even an occupied API port must not prevent the desktop recorder from starting.
    let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = occupied.local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("metal-ipc-{}-{port}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let launch = |arg: &str| {
        Command::new(env!("CARGO_BIN_EXE_metal"))
            .arg(arg)
            .env("METAL_HOME", &dir)
            .env("METAL_PORT", port.to_string())
            .spawn()
            .unwrap()
    };
    let mut child = launch("background");
    let started = Instant::now();
    loop {
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "No local IPC listener"
        );
        #[cfg(windows)]
        if dir.join("pipe-id").exists() {
            break;
        }
        #[cfg(unix)]
        if dir.join("desktop.sock").exists() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    thread::sleep(Duration::from_millis(100));
    assert!(launch("status").wait().unwrap().success());
    assert!(launch("quit").wait().unwrap().success());
    assert!(child.wait().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "Run on Xorg with xrandr installed"]
fn automatically_follows_game_process() {
    let app = Metal::launch();
    let mut settings = app.api(json!({"cmd":"state"}))["settings"].clone();
    assert_eq!(settings["mode"], "games");
    assert_eq!(settings["alerts"], true);
    let name = format!("game{}", std::process::id());
    settings["games"] = json!(name.to_uppercase());
    app.api(json!({"cmd":"settings","settings":settings}));
    let exe = app.dir.join(&name);
    std::os::unix::fs::symlink("/bin/sleep", &exe).unwrap();
    let mut game = Command::new(exe).arg("12").spawn().unwrap();
    let wait_for = |expected: bool| {
        let start = Instant::now();
        loop {
            let state = app.api(json!({"cmd":"state"}));
            if state["recording"] == expected {
                return state;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "Unexpected capture state: {state}"
            );
            thread::sleep(Duration::from_millis(100));
        }
    };
    assert_eq!(wait_for(true)["game"], name);
    thread::sleep(Duration::from_secs(2));
    game.kill().unwrap();
    game.wait().unwrap();
    assert_eq!(wait_for(false)["paused"], false);
}
