use super::*;
use capture::Action;
use std::io::{Seek, SeekFrom};
use tiny_http::{Header, Method, Request, Response, ResponseBox, Server};

pub fn header(req: &Request, name: &'static str) -> String {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.to_string())
        .unwrap_or_default()
}
fn h(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).unwrap()
}
pub fn text(body: impl Into<String>, mime: &str) -> ResponseBox {
    Response::from_string(body)
        .with_header(h("Content-Type", mime))
        .with_header(h("Cache-Control", "no-store"))
        .with_header(h("X-Content-Type-Options", "nosniff"))
        .boxed()
}
pub fn html(body: impl Into<String>) -> ResponseBox {
    text(body, "text/html; charset=utf-8")
}
pub fn data(v: Value) -> ResponseBox {
    text(v.to_string(), "application/json")
}
pub fn body(req: &mut Request) -> Result<Value> {
    let mut bytes = Vec::new();
    req.as_reader().take(262145).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 262144, "Request too large");
    Ok(serde_json::from_slice(&bytes)?)
}
pub fn receive(req: &mut Request, path: &Path) -> Result<()> {
    let len = req.body_length().context("Content length required")?;
    ensure!(
        len > 0 && len as u64 + 104857600 < fs2::available_space(".")?,
        "File too large or empty"
    );
    let mut file = File::create(path)?;
    ensure!(
        std::io::copy(req.as_reader(), &mut file)? == len as u64,
        "Incomplete upload"
    );
    Ok(())
}
pub fn video(req: &Request, path: &Path) -> Result<ResponseBox> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut start = 0;
    let mut end = size.saturating_sub(1);
    let mut code = 200;
    let mut headers = vec![
        h("Content-Type", "video/mp4"),
        h("Accept-Ranges", "bytes"),
        h("X-Content-Type-Options", "nosniff"),
    ];
    if let Some((a, b)) = header(req, "Range")
        .strip_prefix("bytes=")
        .and_then(|v| v.split_once('-'))
    {
        if a.is_empty() {
            start = size.saturating_sub(b.parse()?)
        } else {
            start = a.parse()?;
            if !b.is_empty() {
                end = end.min(b.parse()?);
            }
        }
        if start > end || start >= size {
            return Ok(Response::empty(416).boxed());
        }
        file.seek(SeekFrom::Start(start))?;
        code = 206;
        headers.push(h("Content-Range", &format!("bytes {start}-{end}/{size}")));
    }
    let len = end - start + 1;
    Ok(Response::new(
        code.into(),
        headers,
        file.take(len),
        Some(len as usize),
        None,
    )
    .boxed())
}
pub fn serve(server: Server, app: App, base: String) {
    let server = Arc::new(server);
    for _ in 0..4 {
        let (server, app, base) = (server.clone(), app.clone(), base.clone());
        thread::spawn(move || {
            for mut req in server.incoming_requests() {
                let result = route(&mut req, &app, &base);
                reply(req, result);
            }
        });
    }
}
pub fn reply(req: Request, result: Result<ResponseBox>) {
    let response = result.unwrap_or_else(|e| {
        Response::from_string(json!({"error":format!("{e:#}")}).to_string())
            .with_status_code(400)
            .with_header(h("Content-Type", "application/json"))
            .boxed()
    });
    let _ = req.respond(response);
}
fn route(req: &mut Request, app: &App, base: &str) -> Result<ResponseBox> {
    ensure!(
        format!("http://{}", header(req, "Host")) == base,
        "Wrong host"
    );
    let url = req.url().to_string();
    if url == "/" {
        return Ok(html(include_str!("index.html"))
            .with_header(h("X-Frame-Options", "DENY"))
            .with_header(h("Referrer-Policy", "no-referrer")));
    }
    if url == "/app.js" {
        return Ok(text(
            include_str!("app.js"),
            "text/javascript; charset=utf-8",
        ));
    }
    if url == "/logo.svg" {
        return Ok(text(include_str!("../metal.svg"), "image/svg+xml"));
    }
    if url == "/dota2" && req.method() == &Method::Post {
        let v = body(req)?;
        ensure!(v["auth"]["token"] == app.integration_token, "Unauthorized");
        for (field, title) in [("kills", "Kill"), ("assists", "Assist")] {
            if let (Some(prev), Some(current)) = (
                v["previously"]["player"][field].as_u64(),
                v["player"][field].as_u64(),
            ) && current > prev
            {
                app.tx
                    .send(Action::Event(format!("Dota 2 · {title}"), 0, 2, true))?;
                break;
            }
        }
        return Ok(data(json!({"ok":true})));
    }
    if url == "/cs2" && req.method() == &Method::Post {
        let v = body(req)?;
        ensure!(v["auth"]["token"] == app.integration_token, "Unauthorized");
        let player = &v["player"];
        if player["steamid"] == v["provider"]["steamid"] {
            let kills = player["state"]["round_kills"].as_u64().unwrap_or(0);
            if let Some(prev) = v
                .pointer("/previously/player/state/round_kills")
                .and_then(Value::as_u64)
                && kills > prev
            {
                let name = match kills {
                    1 => "Kill".into(),
                    5 => "Ace".into(),
                    _ => format!("{kills}K"),
                };
                app.tx.send(Action::Event(name, 0, 2, true))?;
            }
            if v.pointer("/previously/round/phase").is_some()
                && v["round"]["phase"] == "over"
                && v["round"]["win_team"].is_string()
                && v["round"]["win_team"] == player["team"]
            {
                app.tx.send(Action::Event("Round win".into(), 0, 1, true))?;
            }
        }
        return Ok(data(json!({"ok":true})));
    }
    if let Some(id) = url
        .strip_prefix("/thumbnail/")
        .and_then(|s| s.strip_prefix(&app.token))
        .and_then(|s| s.strip_prefix('/'))
    {
        ensure!(media::valid(id), "Invalid thumbnail");
        let file = File::open(media::path(id, "jpg"))?;
        return Ok(Response::from_file(file)
            .with_header(h("Content-Type", "image/jpeg"))
            .boxed());
    }
    if let Some(token) = url
        .strip_prefix("/media/")
        .and_then(|s| s.strip_prefix(&app.token))
        .and_then(|s| s.strip_prefix('/'))
    {
        let clip = media::get(token)?;
        if clip.kind == "sticker" {
            let mut file = File::open(clip.path())?;
            let mut bytes = [0; 12];
            file.read_exact(&mut bytes)?;
            file.rewind()?;
            let mime = if bytes.starts_with(b"GIF") {
                "image/gif"
            } else if bytes.starts_with(b"RIFF") {
                "image/webp"
            } else if bytes.starts_with(b"\x89PNG") {
                "image/png"
            } else {
                "image/jpeg"
            };
            return Ok(Response::from_file(file)
                .with_header(h("Content-Type", mime))
                .with_header(h("X-Content-Type-Options", "nosniff"))
                .boxed());
        }
        return video(req, &clip.path());
    }
    ensure!(
        req.method() == &Method::Post && header(req, "X-Metal") == app.token,
        "Unauthorized"
    );
    if url == "/import" {
        let tmp = Path::new("jobs").join(id());
        let name = String::from_utf8_lossy(&get_name(&header(req, "X-Name"))?).to_string();
        if let Err(e) = receive(req, &tmp) {
            let _ = fs::remove_file(tmp);
            return Err(e);
        }
        if header(req, "X-Medal") == "1" {
            let modified = header(req, "X-Modified").parse().unwrap_or_default();
            let result = media::migrate(app, &tmp, name, modified);
            let _ = fs::remove_file(tmp);
            return Ok(data(json!({"message":result?})));
        }
        app.job(move |app| {
            let result = media::import(app, tmp.clone(), name);
            let _ = fs::remove_file(tmp);
            result
        });
        return Ok(data(json!({"ok":true})));
    }
    ensure!(url == "/api", "Unknown endpoint");
    let v = body(req)?;
    Ok(data(dispatch(app, base, &v)?))
}
pub fn dispatch(app: &App, base: &str, v: &Value) -> Result<Value> {
    let cmd = v["cmd"].as_str().unwrap_or_default();
    let key = v["id"].as_str().unwrap_or_default().to_owned();
    match cmd {
        "state" => {
            let config = app.config();
            let s = app.status.lock().unwrap();
            return Ok(
                json!({"version":env!("CARGO_PKG_VERSION"),"free_mb":fs2::available_space(".")?/1048576,"presets":controls::PRESETS,"settings":config,"message":s.message,"paused":s.paused,"recording":s.recording,"seconds":s.seconds,"game":s.game,"jobs":s.jobs,"warnings":s.warnings,"marks":s.bookmarks,"hotkey":s.hotkey,"os":env::consts::OS,"dir":env::current_dir()?.join("library")}),
            );
        }
        "list" => {
            let mut items = vec![];
            for c in media::list()? {
                let local = c.path().exists();
                let preview = media::path(&c.id, "jpg").exists();
                let mut item = serde_json::to_value(c)?;
                item["thumbnail"] = json!(preview);
                item["local"] = json!(local);
                items.push(item);
            }
            return Ok(json!(items));
        }
        "settings" => {
            let c: Settings = serde_json::from_value(v["settings"].clone())?;
            c.validate()?;
            ensure!(
                !app.status.lock().unwrap().recording,
                "Stop capture before changing settings"
            );
            let mut config = app.settings.lock().unwrap();
            if config.login != c.login {
                controls::login(c.login)?;
            }
            save("settings.json", &c)?;
            *config = c;
            drop(config);
            app.tx.send(Action::Refresh)?;
            app.say("Settings saved");
        }
        "integration" => {
            let (game, fields) = match v["game"].as_str() {
                Some("cs2") => ("cs2", "provider player_id player_state round"),
                Some("dota2") => ("dota2", "provider player map"),
                _ => bail!("Unknown game"),
            };
            let data_fields = fields
                .split_whitespace()
                .map(|field| format!(r#""{field}" "1""#))
                .collect::<Vec<_>>()
                .join(" ");
            return Ok(json!({"config":format!(r#""Metal"
{{
 "uri" "{base}/{game}"
 "timeout" "5.0"
 "buffer" "0.1"
 "throttle" "0.1"
 "heartbeat" "15.0"
 "auth" {{ "token" "{}" }}
 "data" {{ {data_fields} }}
}}"#,app.integration_token)}));
        }
        "updates" => app.job(|_| {
            let mut response =
                ureq::get("https://api.github.com/repos/veki34715-create/metal/releases/latest")
                    .header("User-Agent", "metal-replay")
                    .call()?;
            let release: Value = serde_json::from_reader(response.body_mut().as_reader())?;
            let tag = release["tag_name"]
                .as_str()
                .context("No release available")?;
            Ok(
                if tag.trim_start_matches('v') == env!("CARGO_PKG_VERSION") {
                    "Up to date".into()
                } else {
                    format!("Latest release: {tag} · Open Releases to download")
                },
            )
        }),
        "discord" => app.job(move |app| controls::discord(app, &key)),
        "screenshot" => app.tx.send(Action::Screenshot)?,
        "start" => app.tx.send(Action::Start)?,
        "stop" => app.tx.send(Action::Stop)?,
        "quit" => app.tx.send(Action::Quit)?,
        "clip" | "event" => {
            let before = v["before"].as_u64().unwrap_or(0);
            let after = v["after"].as_u64().unwrap_or(0);
            ensure!(
                after <= 120 && before <= 1200,
                "Maximum 120 seconds after an event"
            );
            app.tx.send(Action::Event(
                v["name"]
                    .as_str()
                    .unwrap_or("Replay")
                    .chars()
                    .take(100)
                    .collect(),
                before,
                after,
                cmd == "event",
            ))?;
        }
        "edit" => {
            let edit = serde_json::from_value(v["edit"].clone())?;
            app.job(move |app| media::edit(app, edit));
        }
        "tag" => {
            let _guard = app.library.lock().unwrap();
            let mut c = media::get(&key)?;
            c.name = v["name"].as_str().context("Name required")?.to_owned();
            c.tags = v["tags"].as_str().unwrap_or_default().to_owned();
            c.store()?;
        }
        "folder" => {
            open(
                env::current_dir()?
                    .join("library")
                    .to_str()
                    .context("Path is not Unicode")?,
            )?;
        }
        "upload" => {
            let days = v["days"].as_u64().unwrap_or_default().min(3650);
            let public = v["public"] == true;
            app.job(move |app| cloud::upload(app, &key, days, public));
        }
        "sync" => app.job(cloud::sync),
        "download" => app.job(move |app| cloud::download(app, &key)),
        "free" => app.job(move |app| cloud::free(app, &key)),
        _ => bail!("Unknown command"),
    }
    Ok(json!({"ok":true}))
}
fn get_name(s: &str) -> Result<Vec<u8>> {
    ensure!(
        s.is_ascii() && s.len().is_multiple_of(2) && s.len() < 4096,
        "Invalid name"
    );
    (0..s.len())
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&s[i..i + 2], 16)?))
        .collect()
}
