// Windows Setup carries a compressed, verified private copy of the media tools.
use super::*;

pub fn dependencies() -> bool {
    ["ffmpeg", "ffprobe"].iter().all(|tool| {
        let cmd = command(tool);
        let path = Path::new(cmd.get_program());
        if path.is_absolute() {
            return path.is_file();
        }
        env::var_os("PATH").is_some_and(|paths| {
            env::split_paths(&paths).any(|dir| {
                dir.is_absolute()
                    && dir
                        .join(format!("{tool}{}", env::consts::EXE_SUFFIX))
                        .is_file()
            })
        })
    })
}

#[cfg(windows)]
fn confirm(msg: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let text: Vec<u16> = format!("{msg}\0").encode_utf16().collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            windows_sys::w!("Metal Replay Setup"),
            MB_OKCANCEL | MB_ICONINFORMATION,
        ) == IDOK
    }
}

#[cfg(target_os = "macos")]
pub fn confirm(msg: &str) -> bool {
    command("osascript").args(["-e","on run argv","-e","display dialog (item 1 of argv) with title \"Metal Replay\" buttons {\"Cancel\", \"OK\"} default button \"OK\"","-e","end run","--",msg]).status().is_ok_and(|s|s.success())
}

#[cfg(any(windows, target_os = "macos"))]
pub fn install() -> Result<()> {
    #[cfg(target_os = "macos")]
    let missing = !dependencies();
    #[cfg(windows)]
    let verify = env::args().nth(1).as_deref() == Some("--verify-bundle");
    #[cfg(windows)]
    let destination = {
        if !verify
            && !confirm(
                "Install Metal Replay with a desktop shortcut? FFmpeg and FFprobe are included. Close earlier copies of Metal before continuing. Setup needs about 250 MB of free space.",
            )
        {
            return Ok(());
        }
        PathBuf::from(env::var_os("APPDATA").context("Missing AppData")?)
            .join("Microsoft/Windows/Start Menu/Programs/Metal Replay/Metal Replay.exe")
    };
    #[cfg(target_os = "macos")]
    let destination = {
        let prompt = if missing {
            "Install Metal Replay in your Applications folder and install FFmpeg with Homebrew? This requires an additional download and may take a few minutes."
        } else {
            "Install Metal Replay in your Applications folder and launch it?"
        };
        if !confirm(prompt) {
            return Ok(());
        }
        if missing {
            let brew=["/opt/homebrew/bin/brew","/usr/local/bin/brew"].into_iter().find(|p|Path::new(p).is_file()).context("Install Homebrew from brew.sh or install FFmpeg and FFprobe first. Then run Setup again.")?;
            ensure!(
                command(brew)
                    .args(["install", "ffmpeg"])
                    .status()?
                    .success()
                    && dependencies(),
                "FFmpeg installation failed. Run brew install ffmpeg in Terminal and try again."
            );
        }
        let contents = PathBuf::from(env::var_os("HOME").context("Missing home folder")?)
            .join("Applications/Metal Replay.app/Contents");
        fs::create_dir_all(&contents)?;
        fs::write(
            contents.join("Info.plist"),
            include_bytes!("../packaging/Info.plist"),
        )?;
        contents.join("MacOS/metal")
    };
    let folder = destination
        .parent()
        .context("Invalid installation folder")?;
    fs::create_dir_all(folder)?;
    let temp = folder.join(id());
    #[cfg(target_os = "macos")]
    fs::copy(env::current_exe()?, &temp)?;
    #[cfg(windows)]
    {
        let tools = bundle::tools()?;
        let result = (|| -> Result<()> {
            bundle::extract(&env::current_exe()?, &temp, &tools)?;
            for name in ["ffmpeg", "ffprobe"] {
                let mut cmd = command(name);
                ensure!(
                    Path::new(cmd.get_program()) == tools.join(format!("{name}.exe")),
                    "Incorrect media tool path"
                );
                ensure!(
                    cmd.arg("-version")
                        .stdout(Stdio::null())
                        .status()?
                        .success(),
                    "{name} could not start"
                );
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
    }
    if let Err(e) = fs::rename(&temp, &destination) {
        let _ = fs::remove_file(temp);
        return Err(e).context("Close Metal Replay and retry Setup");
    }
    #[cfg(windows)]
    if verify {
        return Ok(());
    }
    #[cfg(windows)]
    if let Err(e) = desktop_shortcut(&destination) {
        confirm(&format!(
            "Installed in the Start menu. Desktop shortcut unavailable: {e}"
        ));
    }
    Command::new(destination).spawn()?;
    Ok(())
}

#[cfg(windows)]
fn desktop_shortcut(target: &Path) -> Result<()> {
    use windows::Win32::{System::Com::*, UI::Shell::*};
    use windows::core::{HSTRING, Interface};
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| -> Result<()> {
            let desktop = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
            let dir = desktop.to_string();
            CoTaskMemFree(Some(desktop.0.cast()));
            let path = PathBuf::from(dir?).join("Metal Replay.lnk");
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(target))?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(path.as_path()), true)?;
            Ok(())
        })();
        CoUninitialize();
        result
    }
}
