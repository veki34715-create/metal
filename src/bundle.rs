// Fixed order and digests for Gyan's FFmpeg 9.1 Essentials archive.
// Do not extract paths supplied by the payload.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{BufReader, BufWriter, Seek, SeekFrom};

const FILES: [(&str, u64, &str); 4] = [
    (
        "ffmpeg.exe",
        110590976,
        "ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07",
    ),
    (
        "ffprobe.exe",
        110374912,
        "df0199f606faa88e9ad192732a7c3987acfb647663534c297772e17730611a08",
    ),
    (
        "LICENSE",
        35147,
        "8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903",
    ),
    (
        "README.txt",
        43002,
        "693a04eb542211fceb84169b073578311c0fed751d716ff90806e0818c71e780",
    ),
];

#[cfg(windows)]
pub fn tools() -> Result<PathBuf> {
    Ok(
        PathBuf::from(env::var_os("LOCALAPPDATA").context("Missing LocalAppData")?)
            .join("Metal/Tools/ffmpeg-9.1"),
    )
}
fn valid(path: &Path, len: u64, digest: &str) -> Result<bool> {
    let mut f = File::open(path)?;
    if f.metadata()?.len() != len {
        return Ok(false);
    }
    let mut hash = Sha256::new();
    let mut buf = [0; 32768];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        == digest)
}

pub fn extract(source: &Path, app: &Path, dir: &Path) -> Result<()> {
    let mut input = File::open(source)?;
    let end = input.seek(SeekFrom::End(-16))?;
    let mut footer = [0; 16];
    input.read_exact(&mut footer)?;
    let offset = u64::from_le_bytes(footer[..8].try_into()?);
    ensure!(
        &footer[8..] == b"METALXZ1" && offset > 0 && offset < end,
        "Incomplete installer. Download the Windows installer again."
    );
    input.rewind()?;
    let mut exe = File::create_new(app)?;
    ensure!(
        std::io::copy(&mut Read::by_ref(&mut input).take(offset), &mut exe)? == offset,
        "Incomplete application"
    );
    drop(exe);
    fs::create_dir_all(dir)?;
    let stage = dir.join(id());
    fs::create_dir(&stage)?;
    let result = (|| -> Result<()> {
        let mut reader = lzma_rust2::XzReader::new_mem_limit(
            BufReader::new(input.take(end - offset)),
            false,
            160 * 1024,
        );
        for (name, len, digest) in FILES {
            let tmp = stage.join(name);
            let mut out = BufWriter::new(File::create_new(&tmp)?);
            let n = std::io::copy(&mut reader.by_ref().take(len), &mut out)?;
            out.flush()?;
            drop(out);
            ensure!(
                n == len && valid(&tmp, len, digest)?,
                "Integrity check failed for {name}"
            );
        }
        ensure!(reader.read(&mut [0])? == 0, "Unexpected installer content");
        for (name, len, digest) in FILES {
            let dest = dir.join(name);
            if !valid(&dest, len, digest).unwrap_or(false) {
                fs::rename(stage.join(name), dest)
                    .with_context(|| format!("Cannot replace {name}. Close Metal and retry."))?;
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(stage);
    result
}

#[cfg(test)]
#[test]
fn rejects_missing_payload() {
    let path = env::temp_dir().join(id());
    let exe = path.with_extension("exe");
    fs::write(&path, [0u8; 32]).unwrap();
    assert!(extract(&path, &exe, &path).is_err());
    assert!(!exe.exists());
    fs::remove_file(path).unwrap();
}

#[cfg(test)]
#[test]
#[ignore = "Requires a packaged installer in METAL_TEST_BUNDLE"]
fn round_trip() {
    let src = PathBuf::from(env::var_os("METAL_TEST_BUNDLE").unwrap());
    let dir = env::temp_dir().join(id());
    fs::create_dir(&dir).unwrap();
    extract(&src, &dir.join("app.exe"), &dir).unwrap();
    fs::write(dir.join("ffmpeg.exe"), b"broken").unwrap();
    extract(&src, &dir.join("app2.exe"), &dir).unwrap();
    for (name, len, hash) in FILES {
        assert!(valid(&dir.join(name), len, hash).unwrap());
    }
    fs::remove_dir_all(dir).unwrap();
}
