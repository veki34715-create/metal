<p align="center"><img src="metal.svg" width="104" alt="Metal logo"></p>

# Metal

Metal is a free, MIT-licensed gameplay recorder and clip editor. It's an early alternative to Medal for people who want to keep a replay buffer running with a small memory footprint.

Metal Replay opens in a native Rust desktop window built with egui. It works offline and needs no browser or web server. The window talks to the recorder through a Windows named pipe or a private Unix socket. Close it to release the graphics resources while keeping capture active. Metal uses FFmpeg and FFprobe for media processing.

## Install 1.3.0

Download [Metal Setup](https://github.com/veki34715-create/metal/releases/tag/v1.3.0). Windows Setup includes the media tools. Linux and macOS may download additional packages. Before upgrading from a previous version, use Quit Metal in the old dashboard or Windows tray. Closing the old tab alone leaves the recorder running. Keep the existing data folder to retain clips and settings. These builds do not have a publisher certificate or Apple notarization. Verify the SHA256SUMS file before installing.

- **Windows x64** · Run the MetalSetup EXE. It copies Metal Replay to your user Start menu, creates a desktop shortcut and installs its own FFmpeg and FFprobe under `%LOCALAPPDATA%\Metal\Tools\ffmpeg-9.1`. No WinGet, PATH changes or separate downloads are required. Allow 250 MB free for a new installation or 500 MB for repair. Run Setup again to repair damaged tools.
- **macOS Apple silicon** · Extract the ZIP and open Metal Setup. It installs Metal Replay in your personal Applications folder. Install [Homebrew](https://brew.sh) first if you need FFmpeg. macOS may block unnotarized apps.
- **Linux x86-64** · Use Ubuntu 24.04 or a compatible Debian-based distribution with glibc 2.39 or newer. From Downloads run `sudo apt install ./MetalSetup-1.3.0-Linux-x64.deb` and launch Metal Replay in an Xorg session. The terminal command is `metal-replay`.

For a source build, install stable Rust, a recent full FFmpeg with FFprobe, libx264 and drawtext, and X11 development headers on Linux. Run `cargo build --release --locked`. The output is in `target/release`. Run `rustc --edition 2024 packaging/package.rs -o pack`, then `./pack Linux target/release/metal x64` in a clean checkout for Linux packaging. For the Windows installer follow the media and windows-setup jobs in .github/workflows/build.yml. The fourth packaging argument is the verified tools.xz payload.

Windows Setup distributes unmodified [Gyan FFmpeg Essentials 9.1](https://github.com/GyanD/codexffmpeg/releases/tag/9.1) binaries as separate programs under GPLv3. See [FFmpeg source](https://github.com/FFmpeg/FFmpeg/tree/74e4393595), [library information](https://www.gyan.dev/ffmpeg/builds/#libraries), and the accompanying LICENSE and README.txt in the tools directory. Metal itself is MIT licensed.

## Navigate the desktop app

The left rail opens Home, Library, Games, Editor and Sharing. The gear opens Capture. Hover over an icon for its name. Use the arrows in the top bar to go back and forward. Home shows your recent saves and activity for the past seven days. Games uses your recorded clips as cover images.

Library groups clips by local date. Use the sidebar for categories or the toolbar for game, tag, type, sort and search. Select Filters to clear the selection. Click a clip to open its details. Create Link requires a configured server and confirmation before upload. Copy Link copies an existing link.

Icons by [Phosphor](https://phosphoricons.com/), distributed with [MIT notices](packaging/Phosphor-LICENSE).

## Run Metal

1. Open **Metal Replay** from the desktop shortcut, Start menu, Applications folder or Linux app launcher. On a source build run the executable with no arguments. The Library appears in its own window.
2. In **Capture**, choose your monitor, recording mode, replay duration from 15 to 1,200 seconds, and audio sources. Game detection is on by default for new installs. While Metal is running, opening a listed game starts capture and exiting it stops capture. Adjust the process list under Games and integrations. Existing settings are preserved. Choose **Enable game detection** to switch from Manual, or **Resume detection** after stopping manually. Display capture includes everything visible. On Windows, select Auto and enter an exact window title for targeted GDI capture. It may show black frames with protected games. Verify a test clip before playing.
3. Press **F8** (configurable from F1 through F12) to save a replay. A short chime and popup confirm a successful save. Toggle them in Capture. Windows overlays work best in borderless mode. Linux needs a notification service and paplay, aplay or ffplay. Full session mode makes F8 a bookmark key. Stop recording or exit the detected game to finish a session.
4. Open a video in **Library** to rename, tag, share or edit it. Add a cut for each segment, set the in and out points, then reorder cuts. Gain 0 mutes a track and 1 keeps its original volume. Add caption, sticker and sound layers in seconds on the output timeline. Export renders all layers and effects to an MP4.
5. Closing the window leaves Metal running. On Windows, right-click the tray icon to control capture, save a replay or quit. Launch the executable again to reopen it. Choose **Quit Metal** to stop the background process.

Use `metal background` for a headless launch. An existing instance accepts `metal start`, `metal clip`, `metal stop` and `metal quit`. Use a system shortcut for `metal clip` if F8 is unavailable. Run `metal status` to check the background process. Opening a clip with **Open file** uses your default media player. The native window does not use browser speech services.

## Capture support

| Platform | Video | Audio |
| --- | --- | --- |
| Windows | Lean GDI capture, NVIDIA Desktop Duplication with NVENC, or FFmpeg desktop capture with AMD AMF, Intel Quick Sync or x264 | Native WASAPI device and process loopback |
| Linux | Rust X11 Lean or FFmpeg x11grab with xrandr. Use an Xorg session | PulseAudio or PipeWire Pulse sources |
| macOS | CoreGraphics Lean or AVFoundation screen capture with VideoToolbox or x264. Allow Screen Recording and Input Monitoring for F8 | AVFoundation audio devices |

Lean on all platforms defaults to 854 pixels wide at 24 fps. It writes one-second JPEG segments and 48 kHz PCM audio to disk, then encodes MP4 when you save a clip. The replay window rolls forward at one-second granularity. Lean trades disk writes for lower RAM. Full sessions keep all segments until export. Leave room for both the segments and the output file. Hardware modes require a supported GPU, driver and FFmpeg encoder. Windows NVENC uses the display's native resolution.

For Windows audio, choose `system` for a desktop mix or use a list like `game, Discord.exe, Spotify.exe, mic` for independent tracks. Launch each application first. Process capture needs Windows build 20348 or newer. An unavailable source produces a warning and silence. Linux users can list sources with `pactl list short sources`. For macOS, use audio indices from `ffmpeg -f avfoundation -list_devices true -i ""`. Route each application to its own virtual audio device on those platforms.

Game detection matches configured process names every two seconds. For game event integrations, enable the optional HTTP API in Capture, save settings, quit and restart Metal. Use borderless or windowed mode for games that block desktop capture. For Counter-Strike 2, download the private integration file under Capture and put it in `game/csgo/cfg`. The integration listens for round kills, multi-kills, aces and round wins. Other games can send events using the local API.

## Shortcuts and migration

- Select a preset and save. Auto probes encoders and falls back to software if none passes. Add lines like `cs2 = Competitive` to apply game-specific video presets. The process must be listed under game detection.
- Lean uses Rust for capture and invokes external FFmpeg on export. It is video-only on Linux and macOS. Choose Auto to record audio there. Screenshots use the last complete second, so they can be about a second behind. Use `metal screenshot` from a system shortcut while recording.
- Use Import Medal folder to copy local MP4s without re-encoding. Metal preserves file modification dates, skips byte-identical duplicates and never auto-uploads these imports. It cannot retrieve cloud-only clips or social history.
- Connect a Discord channel webhook under Cloud to send a local clip after confirmation. Keep settings private. Check for updates checks the latest GitHub release on request. Install upgrades manually.
- Replace older CS2 integration files. Game integrations now use a separate game token. Dota 2 kill and assist events require GSI and the launch flag shown under Capture.

## Memory and storage

An earlier 1.0.0 35-second Linux Xvfb 1080p test with the default silent Lean preset sampled 3.2 MB at standby and 6.8 MB peak RSS including recorder children before export. Reproduce with `xvfb-run -a -s "-screen 0 1920x1080x24" cargo test --release --locked --test smoke lean_budget -- --ignored --nocapture`. This is a static test screen, not gameplay. Other presets, active displays and platform APIs can use more.

On a Windows 1080p desktop, an early Lean test at the default settings with system audio sampled about 9–11 MB of resident memory during recording. Metal requests a 15,000,000-byte Windows working-set limit. Windows can page out memory to meet this request. Set `METAL_UNCAPPED=1` to disable the limit if the extra page faults hurt frame pacing.

The earlier Windows measurements cover the recorder process. The native window, system cache, GPU buffers, exports and separate FFmpeg capture processes can use substantially more. No cross-platform memory ceiling or comparison against Medal has been established.

Data lives in `%LOCALAPPDATA%\Metal` on Windows and `~/.metal` elsewhere. Set `METAL_HOME` to change it. The library stores local media and JSON metadata. Keep the token and settings files private. Interrupted sessions or failed exports may leave recoverable segments in `buffer` or `jobs`.

## Local API

The HTTP service is off by default. Enable it under Capture and restart Metal or start the recorder with `metal api` to opt in for one session. Read the token from the private `token` file in the data folder. The service listens on 127.0.0.1, port 17848 by default. Change it with `METAL_PORT`. A game can request a highlight using this HTTP request.

```http
POST /api HTTP/1.1
Host: 127.0.0.1:17848
X-Metal: YOUR_LOCAL_TOKEN
Content-Type: application/json

{"cmd":"event","name":"Goal","before":20,"after":3}
```

The previous interval is limited to the configured replay length. Up to 120 seconds of post-event footage can be included. Session mode records a named bookmark instead. Use `{"cmd":"clip"}` to trigger F8 behavior or `{"cmd":"state"}` to inspect the recorder. The local token grants dashboard access, including cloud settings.

## Self-hosted sharing

Run `metal cloud` on a server with its own data directory. Configure the following environment variables.

| Variable | Value |
| --- | --- |
| `METAL_HOME` | Dedicated storage directory, separate from the desktop app |
| `METAL_SECRET` | Random private upload secret, at least 24 characters |
| `METAL_URL` | Public HTTPS origin, for example `https://clips.example.org` |
| `METAL_BIND` | Defaults to `127.0.0.1:17849` |
| `METAL_PROFILE` | Display name for the server's public profile |

Put an HTTPS reverse proxy in front of the service, allowing large uploads and range requests. Enter the URL and secret in **Cloud**. Each server has one owner. Use **Sync library** on other PCs to fetch the index and download individual videos. Freeing space compares the remote file byte for byte with the local copy before removal.

Sharing creates a browser player with Open Graph video metadata. Copy the link from the clip after upload. The profile at `/profile` lists public clips. Unlisted links can be permanent or expire in 14 days. Reuploading replaces the old link. Expiration controls viewing and leaves the owner's copy intact. Automatic uploads use permanent unlisted links. Mobile viewers can open links in a browser. To browse all your own uploads from a phone, open `/library/` over HTTPS with username `metal` and your server secret. Embedding depends on the receiving platform.

## Development

Run `cargo test --locked` for the local API smoke test. Linux CI also exercises replay capture under Xvfb. The project is distributed under the [MIT license](LICENSE). FFmpeg is a separate dependency.
