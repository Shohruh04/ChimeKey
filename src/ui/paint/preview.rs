//! Render the actual window layout and button painter to an isolated memory
//! surface. No desktop pixels, audio, saved transcripts or live key bindings.
use super::*;

#[test]
#[ignore = "renders the README preview with local Windows fonts"]
fn render_readme() {
    let _graphics = shapes::Runtime::start().unwrap();
    let s = Scale(144);
    let (width, height) = (s.px(WIDTH), s.px(HEIGHT));
    unsafe {
        let host = CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            width,
            height,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!host.is_null());
        let app = App::new(host, s);
        assert!(!app.choices.is_empty(), "Install the English pack first");
        let menu = tray::build_menu(&app);
        assert!(!menu.is_null());
        for command in [DICTATE, MEETING, IMPORT, SETTINGS, STARTUP, CHECK, ABOUT] {
            assert_eq!(
                GetMenuState(menu, command as u32, MF_BYCOMMAND) & (MF_GRAYED | MF_DISABLED),
                0
            );
        }
        assert_eq!(
            GetMenuState(menu, COPY as u32, MF_BYCOMMAND) & MF_GRAYED,
            MF_GRAYED
        );
        assert_eq!(
            GetMenuState(menu, STARTUP as u32, MF_BYCOMMAND) & MF_CHECKED != 0,
            tray::enabled()
        );
        DestroyMenu(menu);
        let dc = CreateCompatibleDC(null_mut());
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        assert!(!bmp.is_null());
        let old = SelectObject(dc, bmp);
        draw(&app, dc);
        for id in [
            DICTATE, MEETING, LANGUAGE, SETTINGS, RECORD, IMPORT, COPY, SAVE, ABOUT,
        ] {
            let child = ctrl(host, id);
            let mut rect = RECT::default();
            GetWindowRect(child, &mut rect);
            let mut origin = POINT {
                x: rect.left,
                y: rect.top,
            };
            ScreenToClient(host, &mut origin);
            let r = RECT {
                left: 0,
                top: 0,
                right: rect.right - rect.left,
                bottom: rect.bottom - rect.top,
            };
            let item = DRAWITEMSTRUCT {
                CtlID: id as u32,
                hwndItem: child,
                hDC: dc,
                rcItem: r,
                itemState: if IsWindowEnabled(child) == 0 {
                    ODS_DISABLED
                } else {
                    0
                },
                ..Default::default()
            };
            let checkpoint = SaveDC(dc);
            SetViewportOrgEx(dc, origin.x, origin.y, null_mut());
            IntersectClipRect(dc, 0, 0, r.right, r.bottom);
            paint_button(dc, &item, s, id == DICTATE, 0.);
            RestoreDC(dc, checkpoint);
        }
        GdiFlush();
        let bytes = std::slice::from_raw_parts(data.cast::<u8>(), (width * height * 4) as usize);
        let rgb: Vec<u8> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        DestroyWindow(app.overlay);
        DestroyWindow(host);
        std::fs::create_dir_all("docs").unwrap();
        let file = std::fs::File::create("docs/chimekey.png").unwrap();
        let mut encoder = png::Encoder::new(file, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgb)
            .unwrap();
    }
}
