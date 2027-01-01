// One framed command per connection. No TCP listener is needed by the desktop.
use super::*;
use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};

fn endpoint() -> Result<Name<'static>> {
    #[cfg(windows)]
    {
        let session = fs::read_to_string("pipe-id")?;
        ensure!(media::valid(&session), "Invalid pipe ID");
        Ok(format!("metal-replay-{session}")
            .to_ns_name::<interprocess::local_socket::GenericNamespaced>()?)
    }
    #[cfg(unix)]
    {
        Ok("desktop.sock".to_fs_name::<interprocess::local_socket::GenericFilePath>()?)
    }
}

fn receive(io: &mut Stream, limit: usize) -> Result<Value> {
    let mut size = [0; 4];
    io.read_exact(&mut size)?;
    let len = u32::from_be_bytes(size) as usize;
    ensure!(len <= limit, "Oversized desktop message");
    let mut bytes = vec![0; len];
    io.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}
fn send(io: &mut Stream, v: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(v)?;
    io.write_all(&u32::try_from(bytes.len())?.to_be_bytes())?;
    io.write_all(&bytes)?;
    io.flush()?;
    Ok(())
}
pub fn call(command: Value) -> Result<Value> {
    let mut io = Stream::connect(endpoint()?)?;
    let token = fs::read_to_string("token")?;
    send(&mut io, &json!({"token":token,"command":command}))?;
    let result = receive(&mut io, 16 * 1024 * 1024)?;
    if let Some(msg) = result["error"].as_str() {
        bail!("{msg}")
    }
    Ok(result)
}
pub fn serve(app: App, base: String) -> Result<()> {
    #[cfg(windows)]
    fs::write("pipe-id", id())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if fs::symlink_metadata("desktop.sock").is_ok_and(|m| m.file_type().is_socket()) {
            fs::remove_file("desktop.sock")?;
        }
    }
    let listener = ListenerOptions::new().name(endpoint()?).create_sync()?;
    thread::spawn(move || {
        for mut io in listener.incoming().flatten() {
            let Ok(request) = receive(&mut io, 1024 * 1024) else {
                continue;
            };
            if request["token"] != app.token {
                continue;
            }
            let v = &request["command"];
            let result = match v["cmd"].as_str() {
                Some("quit") => {
                    let _ = send(&mut io, &json!({"ok":true}));
                    let _ = app.tx.send(capture::Action::Quit);
                    break;
                }
                Some("import_local") => import(&app, v),
                _ => web::dispatch(&app, &base, v),
            };
            let _ = send(
                &mut io,
                &result.unwrap_or_else(|e| json!({"error":format!("{e:#}")})),
            );
        }
    });
    Ok(())
}

fn import(app: &App, v: &Value) -> Result<Value> {
    let paths: Vec<PathBuf> = serde_json::from_value(v["paths"].clone())?;
    let medal = v["medal"] == true;
    ensure!(
        !paths.is_empty() && paths.iter().all(|p| p.is_absolute()),
        "Select local media"
    );
    app.job(move |app| {
        let mut files = paths;
        let mut added = 0;
        let mut skipped = 0;
        let mut failed = 0;
        while let Some(path) = files.pop() {
            if path.is_symlink() {
                continue;
            }
            if medal && path.is_dir() {
                for entry in fs::read_dir(path)?.flatten() {
                    files.push(entry.path())
                }
                continue;
            }
            if !path.is_file()
                || (medal
                    && !path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4")))
            {
                continue;
            }
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let modified = path
                .metadata()?
                .modified()
                .ok()
                .and_then(|d| d.duration_since(UNIX_EPOCH).ok())
                .unwrap_or_default()
                .as_secs();
            let tmp = Path::new("jobs").join(id());
            ensure!(
                fs2::available_space("jobs")? > path.metadata()?.len().saturating_add(104857600),
                "Low disk space"
            );
            let result = fs::copy(&path, &tmp)
                .map_err(anyhow::Error::from)
                .and_then(|_| {
                    if medal {
                        media::migrate(app, &tmp, name, modified)
                    } else {
                        media::import(app, tmp.clone(), name)
                    }
                });
            let _ = fs::remove_file(tmp);
            match result {
                Ok(msg) if msg == "Duplicate skipped" => skipped += 1,
                Ok(_) => added += 1,
                Err(_) => failed += 1,
            }
        }
        Ok(format!(
            "{added} imported · {skipped} duplicates · {failed} failed"
        ))
    });
    Ok(json!({"ok":true}))
}
