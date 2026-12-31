use super::*;
use media::Clip;
use tiny_http::{Method, Request, ResponseBox};
fn account(app: &App) -> Result<(String, String)> {
    let c = app.config();
    ensure!(
        !c.cloud.is_empty() && c.key.len() >= 24,
        "Set the cloud URL and secret in Settings"
    );
    Ok((
        c.cloud.trim_end_matches('/').into(),
        format!("Bearer {}", c.key),
    ))
}
pub fn upload(app: &App, key: &str, days: u64, public: bool) -> Result<String> {
    let _guard = app.library.lock().unwrap();
    let (base, auth) = account(app)?;
    let mut c = media::get(key)?;
    ensure!(c.kind == "video", "Share video clips only");
    let file = File::open(c.path())?;
    let share = id();
    ureq::post(format!("{base}/put/{share}"))
        .header("Authorization", &auth)
        .send(file)?;
    c.expires = if days == 0 { 0 } else { now() + 86400 * days };
    c.public = public;
    c.link = format!("{base}/watch/{share}");
    let mut result = ureq::post(format!("{base}/metadata"))
        .header("Authorization", &auth)
        .send(serde_json::to_vec(&c)?)?;
    c = serde_json::from_str(&result.body_mut().read_to_string()?)?;
    c.store()?;
    Ok(format!("Uploaded {}", c.name))
}
fn remote(app: &App) -> Result<Vec<Clip>> {
    let (base, auth) = account(app)?;
    let mut response = ureq::get(format!("{base}/list"))
        .header("Authorization", auth)
        .call()?;
    Ok(serde_json::from_reader(response.body_mut().as_reader())?)
}
pub fn sync(app: &App) -> Result<String> {
    let _guard = app.library.lock().unwrap();
    for c in remote(app)? {
        ensure!(media::valid(&c.id), "Bad remote ID");
        if let Ok(mut local) = media::get(&c.id) {
            local.link = c.link;
            local.expires = c.expires;
            local.public = c.public;
            local.store()?;
        } else {
            c.store()?;
        }
    }
    Ok("Synced cloud library".into())
}
pub fn download(app: &App, key: &str) -> Result<String> {
    let _guard = app.library.lock().unwrap();
    let (base, auth) = account(app)?;
    let c = media::get(key)?;
    ensure!(!c.path().exists(), "Already downloaded");
    let mut response = ureq::get(format!("{base}/get/{key}"))
        .header("Authorization", auth)
        .call()?;
    let tmp = media::path(key, "part");
    let mut file = File::create(&tmp)?;
    std::io::copy(&mut response.body_mut().as_reader(), &mut file)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, c.path())?;
    media::thumbnail(&c);
    Ok("Downloaded".into())
}
pub fn free(app: &App, key: &str) -> Result<String> {
    let _guard = app.library.lock().unwrap();
    let c = media::get(key)?;
    ensure!(
        !c.link.is_empty() && remote(app)?.iter().any(|r| r.id == key && r.link == c.link),
        "Upload this clip first"
    );
    let (base, auth) = account(app)?;
    let mut response = ureq::get(format!("{base}/get/{key}"))
        .header("Authorization", auth)
        .call()?;
    let mut reader = response.body_mut().as_reader();
    let mut local = File::open(c.path())?;
    let mut expected = [0u8; 32768];
    let mut actual = [0u8; 32768];
    loop {
        let count = local.read(&mut expected)?;
        if count == 0 {
            break;
        }
        reader.read_exact(&mut actual[..count])?;
        ensure!(
            actual[..count] == expected[..count],
            "Cloud content differs from local file"
        );
    }
    ensure!(reader.read(&mut actual)? == 0, "Cloud size mismatch");
    drop(local);
    fs::remove_file(c.path())?;
    Ok("Local copy removed".into())
}
fn escaped(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn active(c: &Clip) -> bool {
    c.expires == 0 || c.expires > now()
}
fn route(
    req: &mut Request,
    auth: &str,
    base: &str,
    profile: &str,
    lock: &Mutex<()>,
) -> Result<ResponseBox> {
    let url = req.url().to_owned();
    let (action, key) = url
        .trim_start_matches('/')
        .split_once('/')
        .unwrap_or((&url[1..], ""));
    if action == "profile" {
        let mut page = format!("<h1>{}</h1>", escaped(profile));
        for c in media::list()?.iter().filter(|c| c.public && active(c)) {
            page += &format!(
                "<p><a href=\"{}\">{}</a></p>",
                escaped(&c.link),
                escaped(&c.name)
            );
        }
        return Ok(web::html(format!("{STYLE}{page}")));
    }
    if matches!(action, "watch" | "stream") {
        ensure!(media::valid(key), "Invalid link");
        let clip = media::list()?
            .into_iter()
            .find(|c| c.link.ends_with(&format!("/{key}")) && active(c))
            .context("Share expired or unavailable")?;
        if action == "stream" {
            return web::video(req, &clip.path());
        }
        let title = escaped(&clip.name);
        let video = format!("{base}/stream/{key}");
        return Ok(web::html(format!(
            r#"{STYLE}<title>{title}</title><meta property="og:type" content="video.other"><meta property="og:title" content="{title}"><meta property="og:video" content="{video}"><meta property="og:video:secure_url" content="{video}"><meta property="og:video:type" content="video/mp4"><video playsinline controls src="{video}"></video><h2>{title}</h2><a href="/profile">{}</a>"#,
            escaped(profile)
        )));
    }
    if action == "library" {
        use base64::Engine;
        let password = auth
            .strip_prefix("Bearer ")
            .context("Missing server secret")?;
        let credentials =
            base64::engine::general_purpose::STANDARD.encode(format!("metal:{password}"));
        if web::header(req, "Authorization") != format!("Basic {credentials}") {
            return Ok(tiny_http::Response::empty(401)
                .with_header(
                    tiny_http::Header::from_bytes(
                        "WWW-Authenticate",
                        r#"Basic realm="Metal library""#,
                    )
                    .unwrap(),
                )
                .boxed());
        }
        let mut page = format!("{STYLE}<title>Metal library</title><h1>My clips</h1>");
        if let Some(id) = key.strip_prefix("video/") {
            let clip = media::get(id)?;
            return web::video(req, &clip.path());
        }
        if !key.is_empty() {
            let clip = media::get(key)?;
            page += &format!(
                "<video controls playsinline src=\"/library/video/{key}\"></video><h2>{}</h2><a href=\"/library/\">All clips</a>",
                escaped(&clip.name)
            );
        } else {
            for c in media::list()? {
                page += &format!(
                    "<p><a href=\"/library/{}\">{}</a> · {:.0}s</p>",
                    c.id,
                    escaped(&c.name),
                    c.duration
                );
            }
        }
        return Ok(web::html(page));
    }
    ensure!(web::header(req, "Authorization") == auth, "Unauthorized");
    match action {
        "list" => Ok(web::data(json!(media::list()?))),
        "get" => web::video(req, &media::get(key)?.path()),
        "put" if req.method() == &Method::Post && media::valid(key) => {
            let tmp = media::path(key, "upload");
            web::receive(req, &tmp)?;
            Ok(web::data(json!(true)))
        }
        "metadata" if req.method() == &Method::Post => {
            let mut c: Clip = serde_json::from_value(web::body(req)?)?;
            let share = c
                .link
                .rsplit('/')
                .next()
                .context("Missing share")?
                .to_owned();
            ensure!(media::valid(&share) && media::valid(&c.id), "Invalid ID");
            c.link = format!("{base}/watch/{share}");
            let _guard = lock.lock().unwrap();
            fs::rename(media::path(&share, "upload"), c.path())?;
            c.store()?;
            Ok(web::data(json!(c)))
        }
        _ => bail!("Unknown endpoint"),
    }
}
const STYLE: &str = r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><style>body{background:#101113;color:white;max-width:900px;margin:6vh auto;padding:16px;font:18px system-ui}video{width:100%;max-height:70vh}a{color:#c4fa52}</style>"#;
pub fn serve() -> Result<()> {
    let key = env::var("METAL_SECRET")?;
    ensure!(key.len() >= 24, "Use at least 24 characters");
    let base = env::var("METAL_URL")?.trim_end_matches('/').to_owned();
    ensure!(
        base.starts_with("https://") || base.starts_with("http://127.0.0.1:"),
        "Set the public HTTPS address"
    );
    let profile = env::var("METAL_PROFILE").unwrap_or("Metal".into());
    fs::create_dir_all("library")?;
    let server = Arc::new(
        tiny_http::Server::http(env::var("METAL_BIND").unwrap_or("127.0.0.1:17849".into()))
            .map_err(|e| anyhow::anyhow!("{e}"))?,
    );
    let lock = Arc::new(Mutex::new(()));
    thread::scope(|s| {
        for _ in 0..6 {
            let (server, auth, base, profile, lock) = (
                server.clone(),
                format!("Bearer {key}"),
                &base,
                &profile,
                &lock,
            );
            s.spawn(move || {
                for mut req in server.incoming_requests() {
                    let result = route(&mut req, &auth, base, profile, lock);
                    web::reply(req, result);
                }
            });
        }
    });
    Ok(())
}
