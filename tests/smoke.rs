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
            .arg("background")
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
    app.api(json!({"cmd":"event","name":"Goal","before":3}));
    thread::sleep(Duration::from_secs(3));
    app.api(json!({"cmd":"stop"}));
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let state = app.api(json!({"cmd":"state"}));
        if state["jobs"] == 0 && state["recording"] == false {
            let clip = &app.api(json!({"cmd":"list"}))[0];
            assert_eq!(clip["name"], "Goal", "{state}");
            assert!(clip["duration"].as_f64().unwrap() >= 2.);
            break;
        }
        assert!(Instant::now() < deadline, "{state}");
        thread::sleep(Duration::from_millis(300));
    }
}
