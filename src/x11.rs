use super::*;
use std::ffi::{c_int, c_ulong, c_void};
type Display = *mut c_void;
#[repr(C)]
struct Image {
    width: c_int,
    height: c_int,
    offset: c_int,
    format: c_int,
    data: *const u8,
    order: c_int,
    unit: c_int,
    bit_order: c_int,
    pad: c_int,
    depth: c_int,
    stride: c_int,
    bits: c_int,
    red: c_ulong,
    green: c_ulong,
    blue: c_ulong,
}
#[link(name = "X11")]
unsafe extern "C" {
    fn XInitThreads() -> c_int;
    fn XOpenDisplay(name: *const u8) -> Display;
    fn XCloseDisplay(display: Display) -> c_int;
    fn XDefaultRootWindow(display: Display) -> c_ulong;
    fn XGetImage(
        display: Display,
        root: c_ulong,
        x: c_int,
        y: c_int,
        w: u32,
        h: u32,
        mask: c_ulong,
        format: c_int,
    ) -> *mut Image;
    fn XDestroyImage(image: *mut Image) -> c_int;
    fn XSetErrorHandler(
        handler: unsafe extern "C" fn(Display, *mut c_void) -> c_int,
    ) -> *mut c_void;
}
unsafe extern "C" fn on_error(_: Display, _: *mut c_void) -> c_int {
    0
}
pub fn init() {
    unsafe {
        XInitThreads();
        XSetErrorHandler(on_error);
    }
}
pub struct Surface {
    d: Display,
    root: c_ulong,
    x: i32,
    y: i32,
    sw: usize,
    sh: usize,
    w: usize,
    h: usize,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            XCloseDisplay(self.d);
        }
    }
}
impl Surface {
    pub fn new(c: &Settings) -> Result<Self> {
        ensure!(
            env::var("XDG_SESSION_TYPE").as_deref() != Ok("wayland"),
            "Choose an Xorg session to record the desktop"
        );
        let (sw, sh, x, y) = capture::geometry(c.monitor)?;
        let w = c.width as usize;
        let h = (w * sh / sw) & !1;
        unsafe {
            let d = XOpenDisplay(std::ptr::null());
            ensure!(!d.is_null(), "Cannot open X11 display");
            Ok(Self {
                d,
                root: XDefaultRootWindow(d),
                sw,
                sh,
                x,
                y,
                w,
                h,
            })
        }
    }
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }
    pub fn read(&mut self, out: &mut [u8]) -> Result<()> {
        // Bound readback even on a 4K monitor.
        let mut row = 0;
        for top in (0..self.sh).step_by(96) {
            let rows = (self.sh - top).min(96);
            unsafe {
                let ptr = XGetImage(
                    self.d,
                    self.root,
                    self.x,
                    self.y + top as i32,
                    self.sw as u32,
                    rows as u32,
                    !0,
                    2,
                );
                let im = ptr.as_ref().context("Screen changed. Restart capture.")?;
                if im.bits != 32
                    || im.order != 0
                    || im.red != 0xff0000
                    || im.stride < (self.sw * 4) as i32
                    || im.data.is_null()
                {
                    XDestroyImage(ptr);
                    bail!("Use a 24-bit Xorg display");
                }
                while row < self.h && row * self.sh / self.h < top + rows {
                    let src = im
                        .data
                        .add((row * self.sh / self.h - top) * im.stride as usize);
                    let dst = &mut out[row * self.w * 4..(row + 1) * self.w * 4];
                    for (x, pixel) in dst.chunks_exact_mut(4).enumerate() {
                        std::ptr::copy_nonoverlapping(
                            src.add((x * self.sw / self.w) * 4),
                            pixel.as_mut_ptr(),
                            4,
                        );
                    }
                    row += 1;
                }
                XDestroyImage(ptr);
            }
        }
        Ok(())
    }
}
