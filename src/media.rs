use super::*;
#[derive(Serialize, Deserialize, Clone)]
pub struct Clip {
    pub id: String,
    pub name: String,
    pub game: String,
    pub auto: bool,
    pub marks: Vec<Value>,
    pub created: u64,
    pub tags: String,
    pub tracks: Vec<String>,
    pub duration: f64,
    pub kind: String,
    pub link: String,
    pub expires: u64,
    pub public: bool,
}
impl Clip {
    pub fn new(name: String, game: String, auto: bool, marks: Vec<Value>) -> Self {
        Self {
            id: id(),
            name,
            game,
            auto,
            marks,
            created: now(),
            tags: String::new(),
            tracks: vec![],
            duration: 0.,
            kind: "video".into(),
            link: String::new(),
            expires: 0,
            public: false,
        }
    }
    pub fn path(&self) -> PathBuf {
        path(&self.id, "mp4")
    }
    pub fn store(&self) -> Result<()> {
        save(path(&self.id, "json"), self)
    }
}
pub fn path(id: &str, ext: &str) -> PathBuf {
    Path::new("library").join(format!("{id}.{ext}"))
}
pub fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn get(id: &str) -> Result<Clip> {
    ensure!(valid(id), "Invalid ID");
    load(path(id, "json"))
}
pub fn list() -> Result<Vec<Clip>> {
    let mut clips: Vec<Clip> = fs::read_dir("library")?
        .flatten()
        .filter(|x| x.path().extension().is_some_and(|s| s == "json"))
        .filter_map(|x| load(x.path()).ok())
        .collect();
    clips.sort_by_key(|c| std::cmp::Reverse(c.created));
    Ok(clips)
}
fn probe(path: &Path) -> Result<Value> {
    let result = command("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm,avi,mp3,wav,flac,ogg,aac,mpegts,gif,png_pipe,jpeg_pipe,webp_pipe",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name:stream_tags=handler_name,title",
            "-of",
            "json",
        ])
        .arg(path)
        .output()?;
    ensure!(
        result.status.success(),
        "Unsupported media: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(serde_json::from_slice(&result.stdout)?)
}
fn inspect(clip: &mut Clip, path: &Path) -> Result<()> {
    let data = probe(path)?;
    let streams = data["streams"].as_array().context("No media streams")?;
    clip.tracks = streams
        .iter()
        .filter(|s| s["codec_type"] == "audio")
        .enumerate()
        .map(|(i, s)| {
            s["tags"]["handler_name"]
                .as_str()
                .filter(|t| *t != "SoundHandler")
                .map(str::to_string)
                .unwrap_or(format!("Track {}", i + 1))
        })
        .collect();
    clip.duration = data["format"]["duration"]
        .as_str()
        .and_then(|v| v.parse().ok())
        .unwrap_or_default();
    let video = streams.iter().find(|s| s["codec_type"] == "video");
    clip.kind = match video.and_then(|s| s["codec_name"].as_str()) {
        Some("gif" | "png" | "mjpeg" | "webp")
            if clip.duration == 0. || video.unwrap()["codec_name"] == "gif" =>
        {
            "sticker"
        }
        Some(_) => "video",
        None => "audio",
    }
    .into();
    Ok(())
}
fn ffmpeg() -> Command {
    let mut cmd = command("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-y",
        "-filter_complex_threads",
        "2",
    ]);
    cmd
}
fn finish(mut cmd: Command, mut clip: Clip) -> Result<Clip> {
    let tmp = path(&clip.id, "partial.mp4");
    let output = cmd
        .args(["-movflags", "+faststart"])
        .arg(&tmp)
        .output()
        .context("Install FFmpeg")?;
    if !output.status.success() {
        let _ = fs::remove_file(tmp);
        bail!(
            "FFmpeg {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(900)
                .collect::<String>()
        )
    }
    inspect(&mut clip, &tmp)?;
    fs::rename(tmp, clip.path())?;
    Ok(clip)
}
fn codec(cmd: &mut Command, encoder: &str) {
    if encoder == "auto" || encoder == "lean" || encoder == "libx264" {
        cmd.args([
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-threads", "3",
        ]);
    } else {
        cmd.args(["-c:v", encoder, "-b:v", "8M"]);
    }
}
pub fn replay(dir: &Path, c: &Settings, span: std::ops::Range<u64>, clip: Clip) -> Result<Clip> {
    let mut cmd = ffmpeg();
    let input = |ext: &str| -> Result<String> {
        let list = dir.join(format!("{ext}.txt"));
        let mut out = std::io::BufWriter::new(File::create(&list)?);
        for i in span.clone() {
            writeln!(
                out,
                "{}",
                dir.join(format!("{i}.{ext}"))
                    .display()
                    .to_string()
                    .replace('\\', "/")
            )?;
        }
        out.flush()?;
        Ok(format!(
            "concatf:{}",
            list.display().to_string().replace('\\', "/")
        ))
    };
    let lean = c.encoder == "lean";
    if lean {
        cmd.args(["-f", "mjpeg", "-framerate", &c.fps.to_string()]);
    }
    cmd.args(["-i", &input(capture::extension(c))?]);
    let tracks = c.tracks();
    if cfg!(windows) {
        for i in 0..tracks.len() {
            cmd.args([
                "-f",
                "s16le",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-i",
                &input(&format!("{i}.pcm"))?,
            ]);
        }
    }
    cmd.args(["-map", "0:v:0"]);
    for (i, name) in tracks.iter().enumerate() {
        let map = if cfg!(windows) {
            format!("{}:a", i + 1)
        } else {
            format!("0:a:{i}")
        };
        cmd.args([
            "-map",
            &map,
            &format!("-metadata:s:a:{i}"),
            &format!("handler_name={name}"),
        ]);
    }
    if lean {
        codec(&mut cmd, "lean");
        cmd.args(["-pix_fmt", "yuv420p"]);
    } else {
        cmd.args(["-c:v", "copy"]);
    }
    cmd.args(["-c:a", "aac", "-ar", "48000", "-b:a", "160k"]);
    finish(cmd, clip)
}
pub fn thumbnail(clip: &Clip) {
    if clip.kind == "audio" {
        return;
    }
    let mut cmd = ffmpeg();
    if clip.kind == "video" {
        cmd.args(["-ss", &(clip.duration * 0.25).to_string()]);
    }
    let _ = cmd
        .args(["-threads", "1", "-i"])
        .arg(clip.path())
        .args(["-frames:v", "1", "-vf", "scale=384:-2", "-threads", "1"])
        .arg(path(&clip.id, "jpg"))
        .stderr(Stdio::null())
        .status();
}
pub fn publish(app: &App, clip: Clip) -> Result<String> {
    thumbnail(&clip);
    clip.store()?;
    controls::notify(
        app,
        if clip.kind == "video" {
            "Clip saved"
        } else {
            "Media saved"
        },
    );
    if app.config().auto_upload && clip.kind == "video" {
        cloud::upload(app, &clip.id, 0, false)?;
    }
    Ok(format!("Saved {}", clip.name))
}
pub fn import(app: &App, tmp: PathBuf, name: String) -> Result<String> {
    let mut clip = Clip::new(name, "Import".into(), false, vec![]);
    inspect(&mut clip, &tmp)?;
    if clip.kind == "sticker" {
        fs::rename(tmp, clip.path())?;
    } else {
        let _guard = app.render.lock().unwrap();
        let mut cmd = ffmpeg();
        cmd.args(["-protocol_whitelist", "file", "-i"])
            .arg(&tmp)
            .args([
                "-map",
                "0:v:0?",
                "-map",
                "0:a?",
                "-c:a",
                "aac",
                "-ar",
                "48000",
                "-vf",
                "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p",
            ]);
        codec(&mut cmd, "lean");
        clip = finish(cmd, clip)?;
        fs::remove_file(tmp)?;
    }
    publish(app, clip)
}

#[derive(Deserialize)]
struct Cut {
    id: String,
    start: f64,
    end: f64,
    speed: f64,
    volumes: Vec<f64>,
}
#[derive(Deserialize)]
struct Layer {
    id: String,
    text: String,
    start: f64,
    end: f64,
    x: u32,
    y: u32,
    size: u32,
    color: String,
    volume: f64,
    animate: bool,
}
#[derive(Deserialize)]
pub struct Edit {
    name: String,
    cuts: Vec<Cut>,
    layers: Vec<Layer>,
    format: String,
    effect: String,
    watermark: bool,
    outro: bool,
}
fn gain(v: f64) -> Result<f64> {
    ensure!((0.0..=4.0).contains(&v), "Invalid volume");
    Ok(v)
}
pub fn edit(app: &App, mut edit: Edit) -> Result<String> {
    let guard = app.render.lock().unwrap();
    ensure!(
        (1..=64).contains(&edit.cuts.len()) && edit.layers.len() <= 32,
        "Choose 1–64 cuts and up to 32 layers"
    );
    let clip = Clip::new(edit.name, "Edit".into(), false, vec![]);
    let mut cmd = ffmpeg();
    let mut graph = Vec::new();
    let mut concat = String::new();
    let mut total = 0.;
    let (w, h) = match edit.format.as_str() {
        "vertical" => (1080, 1920),
        "square" => (1080, 1080),
        "720" => (1280, 720),
        _ => (1920, 1080),
    };
    let effect = match edit.effect.as_str() {
        "mono" => ",hue=s=0",
        "vivid" => ",eq=contrast=1.1:saturation=1.4",
        "negative" => ",negate",
        "fade" => ",fade=in:0:12",
        "mirror" => ",hflip",
        _ => "",
    };
    for (i, cut) in edit.cuts.iter().enumerate() {
        let src = get(&cut.id)?;
        ensure!(
            src.kind == "video"
                && cut.start >= 0.
                && cut.end > cut.start
                && cut.end <= src.duration + 0.1
                && (0.25..=4.).contains(&cut.speed),
            "Check cut times and speed"
        );
        let len = cut.end - cut.start;
        let speed = cut.speed;
        let duration = len / speed;
        total += duration;
        cmd.args(["-ss", &cut.start.to_string(), "-t", &len.to_string(), "-i"])
            .arg(src.path());
        graph.push(format!("[{i}:v:0]setpts=(PTS-STARTPTS)/{speed},scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30,format=yuv420p{effect}[v{i}]"));
        let mut channels = String::new();
        for t in 0..src.tracks.len() {
            let v = gain(*cut.volumes.get(t).unwrap_or(&1.))?;
            graph.push(format!("[{i}:a:{t}]asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={v}[a{i}_{t}]"));
            channels += &format!("[a{i}_{t}]");
        }
        let audio = if channels.is_empty() {
            "anullsrc=r=48000:cl=stereo".into()
        } else {
            format!(
                "{channels}amix=inputs={}:normalize=0,atempo={},atempo={}",
                src.tracks.len(),
                speed.sqrt(),
                speed.sqrt()
            )
        };
        graph.push(format!(
            "{audio},apad,atrim=duration={duration},asetpts=PTS-STARTPTS[m{i}]"
        ));
        concat += &format!("[v{i}][m{i}]");
    }
    let font = if cfg!(windows) {
        r"fontfile='C\:/Windows/Fonts/segoeuib.ttf':"
    } else if cfg!(target_os = "macos") {
        "fontfile='/System/Library/Fonts/Supplemental/Arial Bold.ttf':"
    } else {
        ""
    };
    let mut count = edit.cuts.len();
    if edit.outro {
        graph.push(format!("color=c=0x141519:s={w}x{h}:d=2:r=30,drawtext={font}text=METAL:fontsize=90:fontcolor=0xc4fa52:x=(w-tw)/2:y=(h-th)/2[outro]"));
        graph.push("anullsrc=r=48000:cl=stereo:d=2[silence]".into());
        concat += "[outro][silence]";
        count += 1;
    }
    graph.push(format!("{concat}concat=n={count}:v=1:a=1[base][mix]"));
    if edit.watermark {
        edit.layers.push(Layer {
            id: String::new(),
            text: "METAL".into(),
            start: 0.,
            end: total,
            x: 4,
            y: 5,
            size: 32,
            color: "#c4fa52".into(),
            volume: 0.,
            animate: false,
        });
    }
    let mut video = "base".to_owned();
    let mut audio = "[mix]".to_owned();
    let mut inputs = edit.cuts.len();
    let mut mixes = 1;
    let mut files = vec![];
    for (n, l) in edit.layers.iter().enumerate() {
        ensure!(
            l.start >= 0.
                && l.end > l.start
                && l.x <= 100
                && l.y <= 100
                && (8..=1400).contains(&l.size),
            "Invalid layer"
        );
        let (start, end, size) = (l.start, l.end, l.size);
        let x = if l.animate {
            format!("{}-200*max(0,1-(t-{start})*3)", w * l.x / 100)
        } else {
            (w * l.x / 100).to_string()
        };
        let y = h * l.y / 100;
        let enable = format!("enable='between(t,{start},{end})'");
        if l.id.is_empty() {
            ensure!(
                l.color.len() == 7
                    && l.color.starts_with('#')
                    && l.color[1..].bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid color"
            );
            let file = format!("jobs/{}-{n}.txt", clip.id);
            fs::write(&file, &l.text)?;
            graph.push(format!("[{video}]drawtext={font}textfile={file}:expansion=none:fontsize={size}:fontcolor={}:borderw=2:bordercolor=black:x='{x}':y={y}:{enable}[layer{n}]",l.color));
            files.push(file);
        } else {
            let asset = get(&l.id)?;
            let i = inputs;
            inputs += 1;
            if asset.kind == "sticker" {
                cmd.args(["-stream_loop", "-1", "-t", &(end - start).to_string()]);
            }
            cmd.arg("-i").arg(asset.path());
            if asset.kind == "audio" {
                let delay = (start * 1000.) as u64;
                graph.push(format!("[{i}:a:0]atrim=duration={},asetpts=PTS-STARTPTS,volume={},adelay={delay}:all=1[sound{n}]",end-start,gain(l.volume)?));
                mixes += 1;
                audio += &format!("[sound{n}]");
                continue;
            }
            graph.push(format!(
                "[{i}:v]scale={size}:-2,setpts=PTS-STARTPTS+{start}/TB[art{n}]"
            ));
            graph.push(format!(
                "[{video}][art{n}]overlay=x='{x}':y={y}:{enable}:eof_action=repeat[layer{n}]"
            ));
        }
        video = format!("layer{n}");
    }
    graph.push(format!(
        "{audio}amix=inputs={mixes}:duration=first:normalize=0,alimiter=limit=0.98[sound]"
    ));
    cmd.args([
        "-filter_complex",
        &graph.join(";"),
        "-map",
        &format!("[{video}]"),
        "-map",
        "[sound]",
        "-c:a",
        "aac",
        "-ar",
        "48000",
        "-pix_fmt",
        "yuv420p",
    ]);
    codec(&mut cmd, &app.config().encoder);
    let result = finish(cmd, clip);
    for p in files {
        let _ = fs::remove_file(p);
    }
    drop(guard);
    publish(app, result?)
}

// Medal migration is local only, even when automatic uploads are enabled.
pub fn migrate(app: &App, tmp: &Path, name: String, modified: u64) -> Result<String> {
    let _guard = app.render.lock().unwrap();
    let len = tmp.metadata()?.len();
    for entry in fs::read_dir("library")?.flatten() {
        if entry.path().extension().is_some_and(|e| e == "mp4") && entry.metadata()?.len() == len {
            let mut a = File::open(tmp)?;
            let mut b = File::open(entry.path())?;
            let mut left = [0; 16384];
            let mut right = [0; 16384];
            loop {
                let n = a.read(&mut left)?;
                if n == 0 {
                    return Ok("Duplicate skipped".into());
                }
                b.read_exact(&mut right[..n])?;
                if left[..n] != right[..n] {
                    break;
                }
            }
        }
    }
    let mut clip = Clip::new(name, "Medal".into(), false, vec![]);
    inspect(&mut clip, tmp)?;
    ensure!(clip.kind == "video", "Choose a Medal video");
    if modified > 0 && modified <= now() {
        clip.created = modified;
    }
    fs::rename(tmp, clip.path())?;
    thumbnail(&clip);
    clip.store()?;
    Ok("Imported from Medal".into())
}
