<p align="center"><img src="metal.svg" width="104" alt="Metal logo"></p>

# Metal

Metal is a free, MIT-licensed gameplay recorder and clip editor. It's an early alternative to Medal for people who want to keep a replay buffer running with a small memory footprint.

Rust handles recording, hotkeys, audio routing, the replay buffer, editing commands, library management and sharing. A local HTML and JavaScript dashboard runs in your browser. You can close the tab while recording. Metal uses FFmpeg and FFprobe for media processing.

## Run Metal

Install a recent full build of [FFmpeg](https://ffmpeg.org/download.html) with FFprobe, libx264 and drawtext on your PATH. Download a build from [GitHub Actions](https://github.com/veki34715-create/metal/actions) or install stable Rust and run `cargo build --release --locked`. The executable is in `target/release`. On Linux, install the X11 development headers before building.

1. Launch `metal.exe` on Windows or `./metal` on macOS and Linux. Metal opens a private dashboard on localhost.
2. In **Capture**, choose your monitor, recording mode, replay duration from 15 to 1,200 seconds, and audio sources. Save settings, then start recording. Capture includes everything visible on that display.
3. Press **F8** to save a replay. Full session mode makes F8 a bookmark key. Stop recording or exit the detected game to finish a session.
4. Open a video in **Library** to rename, tag, share or edit it. Add a cut for each segment, set the in and out points, then reorder cuts. Gain 0 mutes a track and 1 keeps its original volume. Add caption, sticker and sound layers in seconds on the output timeline. Export renders all layers and effects to an MP4.
5. Closing the tab leaves Metal running. On Windows, right-click the tray icon to control capture, save a replay or quit. Launch the executable again to reopen it. Choose **Quit Metal** to stop the background process.

Use `metal background` for a headless launch. An existing instance accepts `metal start`, `metal clip`, `metal stop` and `metal quit`. Use a system shortcut for `metal clip` if F8 is unavailable. The dashboard can listen for “clip that” using a compatible browser's speech service while the tab is open.

## Capture support

| Platform | Video | Audio |
| --- | --- | --- |
| Windows | Lean GDI capture, NVIDIA Desktop Duplication with NVENC, or FFmpeg desktop capture with AMD AMF, Intel Quick Sync or x264 | Native WASAPI device and process loopback |
| Linux | X11 with xrandr and FFmpeg x11grab. Use an Xorg session | PulseAudio or PipeWire Pulse sources |
| macOS | AVFoundation screen capture with VideoToolbox or x264. Allow Screen Recording and Input Monitoring for F8 | AVFoundation audio devices |

Windows Lean defaults to 854 pixels wide at 24 fps. It writes one-second JPEG segments and 48 kHz PCM audio to disk, then encodes MP4 when you save a clip. The replay window rolls forward at one-second granularity. Lean trades disk writes for lower RAM. Full sessions keep all segments until export. Leave room for both the segments and the output file. Hardware modes require a supported GPU, driver and FFmpeg encoder. Windows NVENC uses the display's native resolution.

For Windows audio, choose `system` for a desktop mix or use a list like `game, Discord.exe, Spotify.exe, mic` for independent tracks. Launch each application first. Process capture needs Windows build 20348 or newer. An unavailable source produces a warning and silence. Linux users can list sources with `pactl list short sources`. For macOS, use audio indices from `ffmpeg -f avfoundation -list_devices true -i ""`. Route each application to its own virtual audio device on those platforms.

Game detection matches configured process names every two seconds. Use borderless or windowed mode for games that block desktop capture. For Counter-Strike 2, download the private integration file under Capture and put it in `game/csgo/cfg`. The integration listens for round kills, multi-kills, aces and round wins. Other games can send events using the local API.

## Memory and storage

On a Windows 1080p desktop, an early Lean test at the default settings with system audio sampled about 9–11 MB of resident memory during recording. Metal requests a 15,000,000-byte Windows working-set limit. Windows can page out memory to meet this request. Set `METAL_UNCAPPED=1` to disable the limit if the extra page faults hurt frame pacing.

These measurements cover the recorder process. Browser tabs, system cache, GPU buffers, exports and separate FFmpeg capture processes can use substantially more. No cross-platform memory ceiling or comparison against Medal has been established.

Data lives in `%LOCALAPPDATA%\Metal` on Windows and `~/.metal` elsewhere. Set `METAL_HOME` to change it. The library stores local media and JSON metadata. Keep the token and settings files private. Interrupted sessions or failed exports may leave recoverable segments in `buffer` or `jobs`.

## Local API

Copy the local API token from Capture. The service listens on 127.0.0.1, port 17848 by default. Change it with `METAL_PORT`. A game can request a highlight using this HTTP request.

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
