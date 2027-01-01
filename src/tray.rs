use super::*;
use capture::Action;
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
const CALLBACK: u32 = WM_APP + 10;

fn menu(window: HWND, app: &App) -> i32 {
    let recording = app.status.lock().unwrap().recording;
    let session = app.config().session;
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, 1, w!("Open Metal"));
        AppendMenuW(
            menu,
            MF_STRING,
            2,
            if recording {
                w!("Stop recording")
            } else {
                w!("Start recording")
            },
        );
        if recording {
            AppendMenuW(
                menu,
                MF_STRING,
                3,
                if session {
                    w!("Add bookmark")
                } else {
                    w!("Save replay")
                },
            );
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 4, w!("Quit Metal"));
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        SetForegroundWindow(window);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            window,
            null(),
        );
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        selected
    }
}
pub fn launch(app: App) -> thread::JoinHandle<()> {
    thread::spawn(move || unsafe {
        let module = GetModuleHandleW(null());
        // The built-in window class owns its message queue on this dedicated UI thread.
        let window = CreateWindowExW(
            0,
            w!("STATIC"),
            w!("Metal Replay"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if window.is_null() {
            return;
        }
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: CALLBACK,
            hIcon: LoadIconW(module, std::ptr::without_provenance(1)),
            ..Default::default()
        };
        let mut last = String::new();
        let mut installed = false;
        let mut msg = MSG::default();
        if SetTimer(window, 1, 700, None) == 0 {
            DestroyWindow(window);
            return;
        }
        while !app.quit.load(Ordering::Acquire) {
            let tip = {
                let state = app.status.lock().unwrap();
                let mode = if state.recording {
                    "Recording"
                } else {
                    "Standby"
                };
                format!("Metal · {mode}\n{}", state.message)
            };
            if tip != last {
                icon.szTip.fill(0);
                for (dst, src) in icon.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
                    *dst = src;
                }
                installed =
                    Shell_NotifyIconW(if installed { NIM_MODIFY } else { NIM_ADD }, &icon) != 0;
                if installed {
                    last = tip;
                }
            }
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break;
            }
            if msg.message != CALLBACK {
                DispatchMessageW(&msg);
                continue;
            }
            let selected = match msg.lParam as u32 {
                WM_LBUTTONUP => 1,
                WM_RBUTTONUP => menu(window, &app),
                _ => continue,
            };
            let action = match selected {
                1 => {
                    if let Err(e) = env::current_exe().and_then(|exe| Command::new(exe).spawn()) {
                        app.say(e);
                    }
                    continue;
                }
                2 => {
                    if app.status.lock().unwrap().recording {
                        Action::Stop
                    } else {
                        Action::Start
                    }
                }
                3 => Action::Event("Replay".into(), 0, 0, false),
                4 => Action::Quit,
                _ => continue,
            };
            let _ = app.tx.send(action);
        }
        KillTimer(window, 1);
        Shell_NotifyIconW(NIM_DELETE, &icon);
        DestroyWindow(window);
    })
}
