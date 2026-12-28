//! Anti-aliased GDI+ paths on the same back buffer as native text.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;

pub struct Runtime(usize);
impl Runtime {
    pub fn start() -> Option<Self> {
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..Default::default()
        };
        let mut token = 0;
        if unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) } == gp::Ok {
            Some(Self(token))
        } else {
            None
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { gp::GdiplusShutdown(self.0) }
    }
}

pub fn panel(dc: HDC, rect: RECT, radius: i32, color: u32) {
    let (x, y) = (rect.left as f32, rect.top as f32);
    let (w, h) = (
        (rect.right - rect.left) as f32,
        (rect.bottom - rect.top) as f32,
    );
    let d = (radius * 2) as f32;
    let d = d.min(w).min(h);
    if w <= 0. || h <= 0. {
        return;
    }
    unsafe {
        if d <= 0. {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, color);
            FillRect(dc, &rect, brush);
            return;
        }
        let mut g = null_mut();
        if gp::GdipCreateFromHDC(dc, &mut g) != gp::Ok {
            return;
        }
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
        gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
        let argb = 0xff000000 | ((color & 255) << 16) | (color & 0xff00) | (color >> 16);
        let mut brush = null_mut();
        if gp::GdipCreateSolidFill(argb, &mut brush) == gp::Ok {
            let mut path = null_mut();
            if gp::GdipCreatePath(gp::FillModeWinding, &mut path) == gp::Ok {
                for (cx, cy, angle) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    gp::GdipAddPathArc(path, cx, cy, d, d, angle, 90.);
                }
                gp::GdipClosePathFigure(path);
                gp::GdipFillPath(g, brush.cast(), path);
                gp::GdipDeletePath(path);
            }
            gp::GdipDeleteBrush(brush.cast());
        }
        gp::GdipDeleteGraphics(g);
    }
}
