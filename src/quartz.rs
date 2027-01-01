use super::*;
use std::ffi::c_void;
type Ref = *mut c_void;
#[repr(C)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, list: *mut u32, n: *mut u32) -> i32;
    fn CGDisplayPixelsWide(id: u32) -> usize;
    fn CGDisplayPixelsHigh(id: u32) -> usize;
    fn CGDisplayCreateImage(id: u32) -> Ref;
    fn CGImageRelease(img: Ref);
    fn CGColorSpaceCreateDeviceRGB() -> Ref;
    fn CGColorSpaceRelease(space: Ref);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        w: usize,
        h: usize,
        bits: usize,
        stride: usize,
        space: Ref,
        flags: u32,
    ) -> Ref;
    fn CGContextDrawImage(ctx: Ref, rect: Rect, image: Ref);
    fn CGContextRelease(ctx: Ref);
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}
pub struct Surface {
    id: u32,
    w: usize,
    h: usize,
}
impl Surface {
    pub fn new(c: &Settings) -> Result<Self> {
        unsafe {
            ensure!(
                CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess(),
                "Grant Screen Recording permission and restart Metal"
            );
            let mut list = [0; 32];
            let mut n = 0;
            ensure!(
                CGGetActiveDisplayList(32, list.as_mut_ptr(), &mut n) == 0 && c.monitor < n,
                "Monitor unavailable"
            );
            let id = list[c.monitor as usize];
            let w = c.width as usize;
            let sw = CGDisplayPixelsWide(id);
            ensure!(sw > 0, "Display unavailable");
            Ok(Self {
                id,
                w,
                h: (w * CGDisplayPixelsHigh(id) / sw) & !1,
            })
        }
    }
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }
    pub fn read(&mut self, out: &mut [u8]) -> Result<()> {
        unsafe {
            let img = CGDisplayCreateImage(self.id);
            ensure!(!img.is_null(), "Display unavailable. Try VideoToolbox.");
            let space = CGColorSpaceCreateDeviceRGB();
            if space.is_null() {
                CGImageRelease(img);
                bail!("RGB unavailable")
            }
            let ctx = CGBitmapContextCreate(
                out.as_mut_ptr().cast(),
                self.w,
                self.h,
                8,
                self.w * 4,
                space,
                0x2006,
            );
            CGColorSpaceRelease(space);
            if !ctx.is_null() {
                CGContextDrawImage(
                    ctx,
                    Rect {
                        x: 0.,
                        y: 0.,
                        w: self.w as f64,
                        h: self.h as f64,
                    },
                    img,
                );
                CGContextRelease(ctx);
            }
            CGImageRelease(img);
            ensure!(!ctx.is_null(), "Cannot scale display");
        }
        Ok(())
    }
}
