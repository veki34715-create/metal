// Run from the repository root with a release binary built on the matching runner.
use std::{env, fs, path::Path, process::Command};
fn main() -> std::io::Result<()> {
    let args: Vec<_> = env::args().collect();
    let platform = &args[1];
    let binary = fs::canonicalize(&args[2])?;
    let arch = &args[3];
    let base = Path::new("dist").canonicalize().or_else(|_| {
        fs::create_dir_all("dist")?;
        fs::canonicalize("dist")
    })?;
    let out = base.join(format!("MetalSetup-1.1.1-{platform}-{arch}.asset"));
    let root = base.join(format!("stage-{platform}-{arch}"));
    fs::create_dir(&root)?;
    match platform.as_str() {
        "Windows" => {
            use std::io::Write;
            let file = out.with_extension("exe");
            let offset = fs::copy(binary, &file)?;
            let mut output = fs::OpenOptions::new().append(true).open(file)?;
            let mut payload = fs::File::open(&args[4])?;
            std::io::copy(&mut payload, &mut output)?;
            output.write_all(&offset.to_le_bytes())?;
            output.write_all(b"METALXZ1")?;
        }
        "Linux" => {
            for d in [
                "DEBIAN",
                "usr/bin",
                "usr/share/applications",
                "usr/share/icons/hicolor/scalable/apps",
                "usr/share/doc/metal-replay",
            ] {
                fs::create_dir_all(root.join(d))?;
            }
            fs::write(
                root.join("DEBIAN/control"),
                "Package: metal-replay\nVersion: 1.1.1\nArchitecture: amd64\nMaintainer: Metal Replay <veki34715-create@users.noreply.github.com>\nDepends: libc6 (>= 2.39), libx11-6, libgl1, libegl1, libxkbcommon-x11-0, libxcursor1, libxi6, libxrandr2, ffmpeg, x11-xserver-utils, xdg-utils\nRecommends: libnotify-bin, libcanberra-gtk3-module, gnome-session-canberra\nDescription: Metal Replay gameplay recorder and clip editor for Xorg\n",
            )?;
            fs::write(
                root.join("usr/share/applications/metal-replay.desktop"),
                "[Desktop Entry]\nType=Application\nName=Metal Replay\nExec=/usr/bin/metal-replay\nIcon=metal-replay\nCategories=AudioVideo;Video;\nTerminal=false\n",
            )?;
            fs::copy(binary, root.join("usr/bin/metal-replay"))?;
            fs::copy(
                "metal.svg",
                root.join("usr/share/icons/hicolor/scalable/apps/metal-replay.svg"),
            )?;
            fs::copy("LICENSE", root.join("usr/share/doc/metal-replay/copyright"))?;
            assert!(
                Command::new("chmod")
                    .args(["-R", "a+rX"])
                    .arg(&root)
                    .status()?
                    .success()
            );
            assert!(
                Command::new("chmod")
                    .arg("755")
                    .arg(root.join("usr/bin/metal-replay"))
                    .status()?
                    .success()
            );
            assert!(
                Command::new("dpkg-deb")
                    .args(["--root-owner-group", "-Zxz", "-z9", "--build"])
                    .arg(&root)
                    .arg(out.with_extension("deb"))
                    .status()?
                    .success()
            );
        }
        "macOS" => {
            let contents = root.join("Metal Setup.app/Contents");
            fs::create_dir_all(contents.join("MacOS"))?;
            let plist = fs::read_to_string("packaging/Info.plist")?
                .replace(">metal<", ">MetalSetup<")
                .replace("create.metal<", "create.metal.setup<")
                .replace(">Metal Replay<", ">Metal Setup<");
            fs::write(contents.join("Info.plist"), plist)?;
            let exe = contents.join("MacOS/MetalSetup");
            fs::copy(binary, &exe)?;
            assert!(
                Command::new("chmod")
                    .arg("755")
                    .arg(exe)
                    .status()?
                    .success()
            );
            if cfg!(target_os = "macos") {
                assert!(
                    Command::new("codesign")
                        .args(["--force", "--sign", "-"])
                        .arg(root.join("Metal Setup.app"))
                        .status()?
                        .success()
                );
            }
            assert!(
                Command::new("zip")
                    .current_dir(root)
                    .arg("-qr9")
                    .arg(out.with_extension("zip"))
                    .arg("Metal Setup.app")
                    .status()?
                    .success()
            );
        }
        _ => panic!("Unknown platform"),
    }
    Ok(())
}
