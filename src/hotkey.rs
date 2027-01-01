#[cfg(windows)]
pub struct Shortcut;
#[cfg(windows)]
impl Shortcut {
    pub fn new(key: u8) -> Option<Self> {
        crate::native::register(key).then_some(Self)
    }
    pub fn pressed(&mut self) -> bool {
        crate::native::pressed()
    }
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
    fn CGPreflightListenEventAccess() -> bool;
}
#[cfg(target_os = "macos")]
pub struct Shortcut(bool, u16);
#[cfg(target_os = "macos")]
impl Shortcut {
    pub fn new(key: u8) -> Option<Self> {
        unsafe {
            CGPreflightListenEventAccess().then_some(Self(
                false,
                [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111][key as usize - 1],
            ))
        }
    }
    pub fn pressed(&mut self) -> bool {
        let down = unsafe { CGEventSourceKeyState(0, self.1) };
        let edge = down && !self.0;
        self.0 = down;
        edge
    }
}

#[cfg(target_os = "linux")]
#[link(name = "X11")]
unsafe extern "C" {
    fn XOpenDisplay(name: *const u8) -> *mut std::ffi::c_void;
    fn XKeysymToKeycode(display: *mut std::ffi::c_void, key: std::ffi::c_ulong) -> u8;
    fn XQueryKeymap(display: *mut std::ffi::c_void, map: *mut u8) -> i32;
    fn XCloseDisplay(display: *mut std::ffi::c_void) -> i32;
}
#[cfg(target_os = "linux")]
pub struct Shortcut {
    display: *mut std::ffi::c_void,
    code: u8,
    down: bool,
}
#[cfg(target_os = "linux")]
impl Shortcut {
    pub fn new(key: u8) -> Option<Self> {
        let display = unsafe { XOpenDisplay(std::ptr::null()) };
        if display.is_null() {
            return None;
        }
        let code = unsafe { XKeysymToKeycode(display, 0xffbd + key as std::ffi::c_ulong) };
        Some(Self {
            display,
            code,
            down: false,
        })
    }
    pub fn pressed(&mut self) -> bool {
        let mut map = [0u8; 32];
        unsafe {
            XQueryKeymap(self.display, map.as_mut_ptr());
        }
        let down = map[(self.code / 8) as usize] & (1 << (self.code % 8)) != 0;
        let edge = down && !self.down;
        self.down = down;
        edge
    }
}
#[cfg(target_os = "linux")]
impl Drop for Shortcut {
    fn drop(&mut self) {
        unsafe {
            XCloseDisplay(self.display);
        }
    }
}
