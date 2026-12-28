use super::*;
#[cfg(test)]
mod preview;

const fn rgb(hex: u32) -> u32 {
    ((hex & 255) << 16) | (hex & 0xff00) | (hex >> 16)
}
pub const INK: u32 = rgb(0x10254c);
pub const PAGE: u32 = rgb(0xf3f7fe);
const MUTED: u32 = rgb(0x4d6181);
const LINE: u32 = rgb(0xdce3ee);
const BLUE: u32 = rgb(0x2156dc);
const TEAL: u32 = rgb(0x155aca);
const WHITE: u32 = rgb(0xffffff);
const RED: u32 = rgb(0xb73545);

pub struct Fonts {
    pub body: HFONT,
    lead: HFONT,
    small: HFONT,
    title: HFONT,
    pub edit: HFONT,
    heading: HFONT,
    italic: HFONT,
    icon: HFONT,
}
impl Fonts {
    pub fn new(s: Scale) -> Self {
        let font = |size, weight| unsafe {
            CreateFontW(
                -s.px(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            )
        };
        let serif = |italic| unsafe {
            CreateFontW(
                -s.px(45),
                0,
                0,
                0,
                400,
                italic,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Georgia"),
            )
        };
        Self {
            heading: serif(0),
            italic: serif(1),
            icon: unsafe {
                CreateFontW(
                    -s.px(17),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    w!("Segoe Fluent Icons"),
                )
            },
            body: font(15, 400),
            lead: font(15, 600),
            small: font(13, 500),
            title: font(24, 650),
            edit: font(18, 400),
        }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        for f in [
            self.body,
            self.lead,
            self.small,
            self.title,
            self.edit,
            self.heading,
            self.italic,
            self.icon,
        ] {
            unsafe {
                DeleteObject(f);
            }
        }
    }
}

struct Canvas {
    dc: HDC,
    s: Scale,
}
impl Canvas {
    fn panel(&self, rect: RECT, radius: i32, color: u32) {
        shapes::panel(self.dc, rect, self.s.px(radius), color);
    }

    fn text(&self, rect: RECT, title: &str, font: HFONT, color: u32, alignment: u32) {
        let mut area = rect;
        unsafe {
            let old = SelectObject(self.dc, font);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, color);
            DrawTextW(
                self.dc,
                wide(title).as_ptr(),
                -1,
                &mut area,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | alignment,
            );
            SelectObject(self.dc, old);
        }
    }

    fn meter(&self, x: i32, y: i32, level: f32) {
        for i in 0..10 {
            let color = if (i as f32) < level.sqrt() * 10.0 {
                TEAL
            } else {
                LINE
            };
            self.panel(self.s.rect(x + i * 5, y, 3, 13), 1, color);
        }
    }
}

const TRACK: u32 = rgb(0xe3ebfb);
const LIGHT: u32 = rgb(0x536989);

fn blend(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let from = ((a >> shift) & 255) as f32;
        let to = ((b >> shift) & 255) as f32;
        ((from + (to - from) * t).round() as u32) << shift
    };
    channel(0) | channel(8) | channel(16)
}

pub fn button(info: &DRAWITEMSTRUCT, scale: Scale, active: bool) {
    unsafe {
        let r = info.rcItem;
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let dc = CreateCompatibleDC(info.hDC);
        let bmp = CreateCompatibleBitmap(info.hDC, w, h);
        let old = SelectObject(dc, bmp);
        paint_button(dc, info, scale, active, motion::amount(info.hwndItem));
        BitBlt(info.hDC, r.left, r.top, w, h, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
}

fn paint_button(dc: HDC, info: &DRAWITEMSTRUCT, scale: Scale, active: bool, hover: f32) {
    let view = Canvas { dc, s: scale };
    let id = info.CtlID as usize;
    let caption = window_text(info.hwndItem);
    let pressed = info.itemState & ODS_SELECTED != 0;
    let disabled = info.itemState & ODS_DISABLED != 0;
    let focused = info.itemState & ODS_FOCUS != 0 && motion::focus_visible();
    let base = match id {
        DICTATE | MEETING => TRACK,
        IMPORT | COPY | SAVE | CHECK => WHITE,
        _ => PAGE,
    };
    let (mut fill, mut color) = match id {
        RECORD if caption.starts_with("Stop") || caption.starts_with("Cancel") => (RED, WHITE),
        RECORD => (BLUE, WHITE),
        PAUSE | CHECK => (TRACK, INK),
        SETTINGS if active => (INK, WHITE),
        DICTATE | MEETING if active => (WHITE, INK),
        LANGUAGE | SETTINGS => (WHITE, INK),
        _ => (base, LIGHT),
    };
    if disabled && !active {
        color = rgb(0x8998b0);
        if id == RECORD {
            fill = TRACK;
        }
    } else if pressed {
        fill = INK;
        color = WHITE;
    }
    if !disabled && !pressed {
        let destination = if fill == BLUE {
            rgb(0x1340b9)
        } else if fill == RED {
            rgb(0x982237)
        } else if fill == INK {
            BLUE
        } else if active {
            rgb(0xf4f8ff)
        } else {
            rgb(0xd3e2fe)
        };
        fill = blend(fill, destination, hover);
        if color != WHITE {
            color = blend(color, BLUE, hover);
        }
    }
    let r = info.rcItem;
    if matches!(id, DICTATE | MEETING) {
        view.panel(r, 0, PAGE);
        let x = if id == DICTATE { -4 } else { -139 };
        view.panel(scale.rect(x, -4, 272, 46), 23, TRACK);
    } else {
        view.panel(r, 0, base);
    }
    let edge = if focused {
        2
    } else if matches!(id, LANGUAGE | SETTINGS) {
        1
    } else {
        0
    };
    if edge > 0 {
        view.panel(
            r,
            22,
            if focused {
                BLUE
            } else {
                blend(LINE, rgb(0x99b5ee), hover)
            },
        );
    }
    let pad = scale.px(edge);
    let mut inner = RECT {
        left: r.left + pad,
        top: r.top + pad,
        right: r.right - pad,
        bottom: r.bottom - pad,
    };
    view.panel(inner, 22 - edge, fill);
    let icon = match id {
        SETTINGS => "\u{e713}",
        DICTATE => "\u{e720}",
        MEETING => "\u{e716}",
        IMPORT => "\u{e8e5}",
        COPY => "\u{e8c8}",
        SAVE => "\u{e74e}",
        ABOUT => "\u{e946}",
        RECORD if caption.starts_with("Stop") || caption.starts_with("Cancel") => "\u{e71a}",
        RECORD if caption.ends_with("meeting") => "\u{e768}",
        RECORD => "\u{e720}",
        LANGUAGE => "\u{e774}",
        _ => "",
    };
    let selected = unsafe { SendMessageW(info.hwndItem, WM_GETFONT, 0, 0) as HFONT };
    let glyph_font = unsafe {
        CreateFontW(
            -scale.px(if id == SETTINGS { 20 } else { 16 }),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            w!("Segoe Fluent Icons"),
        )
    };
    if id == SETTINGS {
        view.text(r, icon, glyph_font, color, DT_CENTER);
    } else {
        if !icon.is_empty() {
            let left = scale.px(match id {
                RECORD => 20,
                LANGUAGE => 14,
                DICTATE | MEETING => 16,
                _ => 8,
            });
            view.text(
                RECT {
                    left,
                    right: left + scale.px(20),
                    ..r
                },
                icon,
                glyph_font,
                color,
                DT_CENTER,
            );
            inner.left += scale.px(22);
        }
        if id == LANGUAGE {
            inner.left = scale.px(42);
            inner.right -= scale.px(31);
            view.text(
                RECT {
                    left: inner.right,
                    right: r.right - scale.px(9),
                    ..r
                },
                "\u{e70d}",
                glyph_font,
                MUTED,
                DT_CENTER,
            );
        }
        view.text(
            inner,
            &caption,
            selected,
            color,
            if id == LANGUAGE { DT_LEFT } else { DT_CENTER },
        );
    }
    unsafe {
        DeleteObject(glyph_font);
    }
}

impl Canvas {
    fn wave(&self, y: i32, level: f32, live: bool) {
        for i in -44i32..=44 {
            let x = i as f32;
            let lobe = |center: f32, width: f32| (-((x - center) / width).powi(2)).exp();
            let envelope = 0.9 * lobe(-17., 6.)
                + 0.62 * lobe(14., 8.)
                + 0.48 * lobe(-3., 4.)
                + 0.26 * lobe(29., 5.);
            let shape = (0.32 + 0.68 * (x * 1.43 + 0.6).sin().abs()) * envelope;
            let height = if live {
                4. + shape * 72. * level.sqrt()
            } else {
                4. + shape * 67.
            };
            let mix = ((x.abs() / 44.).powf(1.45) * 195.) as u32;
            let color = rgb(((30 + mix) << 16) | ((82 + mix * 3 / 4) << 8) | 231);
            self.panel(
                self.s.rect(
                    WIDTH / 2 + i * 6 - 2,
                    y - (height as i32) / 2,
                    4,
                    height as i32,
                ),
                2,
                color,
            );
        }
    }
    fn title(&self, first: &str, second: &str, f: &Fonts) {
        self.text(self.s.rect(37, 98, 435, 65), first, f.heading, INK, DT_LEFT);
        let mut size = SIZE::default();
        unsafe {
            let old = SelectObject(self.dc, f.heading);
            GetTextExtentPoint32W(
                self.dc,
                wide(first).as_ptr(),
                first.encode_utf16().count() as i32,
                &mut size,
            );
            SelectObject(self.dc, old);
        }
        let mut r = self.s.rect(46, 98, 420, 65);
        r.left += size.cx;
        self.text(r, second, f.italic, BLUE, DT_LEFT);
    }
}

fn draw(app: &App, dc: HDC) {
    let s = app.scale;
    let f = &app.fonts;
    let c = Canvas { dc, s };
    let rect = |x, y, w, h| s.rect(x, y, w, h);
    let label =
        |x, y, w, h, t: &str, font, color| c.text(rect(x, y, w, h), t, font, color, DT_LEFT);
    c.panel(rect(0, 0, WIDTH, HEIGHT), 0, PAGE);
    let size = s.px(48);
    unsafe {
        let logo = LoadImageW(
            GetModuleHandleW(null()),
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        );
        DrawIconEx(
            dc,
            s.px(34),
            s.px(20),
            logo,
            size,
            size,
            0,
            null_mut(),
            DI_NORMAL,
        );
    }
    label(90, 22, 170, 42, "ChimeKey", f.title, INK);
    c.panel(rect(268, 21, 272, 46), 23, TRACK);
    c.panel(rect(36, 87, 772, 1), 0, LINE);
    c.panel(rect(37, 213, 770, 315), 20, rgb(0xe9effb));
    c.panel(rect(36, 210, 772, 315), 20, LINE);
    c.panel(rect(37, 211, 770, 313), 19, WHITE);
    if app.settings {
        c.title("Your", "settings", f);
        label(
            39,
            166,
            742,
            25,
            "Choose Dictation or Meeting above to return to your transcript.",
            f.body,
            MUTED,
        );
        label(62, 232, 260, 25, "Vocabulary", f.lead, INK);
        label(
            62,
            258,
            698,
            24,
            "Separate names or technical terms with commas. This list lasts until you quit.",
            f.body,
            MUTED,
        );
        c.panel(rect(62, 287, 718, 48), 10, LINE);
        c.panel(rect(63, 288, 716, 46), 9, WHITE);
        c.panel(rect(62, 356, 718, 1), 0, LINE);
        label(
            62,
            373,
            685,
            28,
            &format!("ChimeKey   v{}", updates::VERSION),
            f.lead,
            INK,
        );
        label(
            62,
            459,
            501,
            28,
            "Startup opens the tray icon. Recording stays off.",
            f.body,
            MUTED,
        );
    } else {
        let paused = app.active.as_ref().is_some_and(|a| a.control.paused());
        if app.meeting {
            c.title("Meeting", "notes", f);
            let line = match &app.active {
                None => "All computer audio. Ask everyone before you start.",
                Some(rec) if rec.mode.uses_mic() => {
                    "Computer audio and mic, even if muted in the call."
                }
                _ => "Computer audio only. Your microphone is off.",
            };
            label(39, 166, 477, 26, line, f.body, MUTED);
        } else if app.importing() {
            c.title("Audio", "file", f);
            label(
                39,
                166,
                504,
                26,
                "Reading a WAV file. Your microphone is off.",
                f.body,
                MUTED,
            );
        } else {
            c.title("Voice", "typing", f);
            if app.hotkey {
                label(39, 165, 42, 27, "Hold", f.body, MUTED);
                for (x, w, key) in [(81, 44, "Ctrl"), (132, 40, "Alt"), (179, 65, "Space")] {
                    c.panel(rect(x, 165, w, 27), 6, rgb(0xd4def1));
                    c.panel(rect(x + 1, 166, w - 2, 24), 5, WHITE);
                    c.text(rect(x, 164, w, 27), key, f.small, INK, DT_CENTER);
                }
                label(
                    253,
                    165,
                    356,
                    27,
                    "to dictate into a text field.",
                    f.body,
                    MUTED,
                );
            } else {
                label(
                    39,
                    165,
                    510,
                    27,
                    "Click Start dictation to write here.",
                    f.body,
                    MUTED,
                );
            }
        }
        label(62, 232, 111, 35, "Transcript", f.lead, INK);
        label(155, 232, 73, 35, &timestamp(app.seconds), f.small, MUTED);
        if app.active.is_some() && !app.importing() {
            label(240, 232, 38, 35, "Mic", f.small, MUTED);
            c.meter(269, 243, app.mic_level);
            if app.meeting {
                label(342, 232, 55, 35, "System", f.small, MUTED);
                c.meter(396, 243, app.output_level);
            }
        }
        c.panel(rect(62, 279, 720, 1), 0, LINE);
        if !app.has_text() {
            c.wave(
                357,
                app.mic_level.max(app.output_level),
                app.active.is_some(),
            );
            let (main, hint) = if app.importing() {
                (
                    "Transcribing audio",
                    "Your WAV file stays on this PC. Press Esc to cancel.",
                )
            } else if paused {
                ("Paused", "Resume to keep transcribing.")
            } else if app.active.as_ref().is_some_and(|r| r.control.stopped()) {
                ("Finishing up", "Your transcript will appear here.")
            } else if app.active.is_some() {
                (
                    "Waiting for speech",
                    "Your words will appear here as you speak.",
                )
            } else if app.meeting {
                (
                    "Ready for your call",
                    "Start a meeting to see a live transcript with timestamps.",
                )
            } else {
                (
                    "Ready when you are",
                    "Start dictation and speak into your microphone.",
                )
            };
            c.text(rect(70, 407, 704, 34), main, f.title, INK, DT_CENTER);
            c.text(rect(70, 447, 704, 25), hint, f.body, MUTED, DT_CENTER);
        }
    }
    let color = if app.error { RED } else { BLUE };
    label(
        39,
        541,
        25,
        38,
        if app.error { "\u{e7ba}" } else { "\u{e72e}" },
        f.icon,
        color,
    );
    label(
        67,
        541,
        634,
        38,
        &app.status,
        f.body,
        if app.error { RED } else { MUTED },
    );
}

pub fn paint_window(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let output = BeginPaint(hwnd, &mut ps);
        APP.with(|app| {
            let Ok(state) = app.try_borrow() else { return };
            let Some(app) = state.as_ref() else { return };
            let s = app.scale;
            let (width, height) = (s.px(WIDTH), s.px(HEIGHT));
            let dc = CreateCompatibleDC(output);
            let bmp = CreateCompatibleBitmap(output, width, height);
            let old = SelectObject(dc, bmp);
            draw(app, dc);
            BitBlt(output, 0, 0, width, height, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        });
        EndPaint(hwnd, &ps);
    }
}
