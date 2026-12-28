use crate::{
    engine::{Plan, Progress, VERSION},
    files::ASSETS,
    platform,
};
use anyhow::Result;
use gpui::{Context, Render, Window, prelude::*, rgb};
use std::{
    cell::RefCell,
    ptr::null,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Instant,
};
use windows_sys::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::w,
};
#[path = "../../src/ui/kit.rs"]
mod kit;
use kit::*;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn message(hwnd: HWND, text: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(hwnd, wide(text).as_ptr(), w!("ChimeKey Setup"), flags) }
}
fn menu_anchor(hwnd: HWND, p: &mut POINT) {
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);
        p.x = p.x * rect.right / WIDTH;
        p.y = p.y * rect.bottom / HEIGHT;
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, p);
    }
}
const WIDTH: i32 = 740;
const HEIGHT: i32 = 574;
const BROWSE: usize = 11;
const PACKS: usize = 12;
const MENU: usize = 13;
const DESKTOP: usize = 14;
const STARTUP: usize = 15;
const RESET: usize = 16;
const CANCEL: usize = 17;
const ACTION: usize = 18;
const PACK_BASE: usize = 1100;
const EN_RU: usize = 19;
const UZBEK: usize = 20;
const BOTH: usize = 21;
const SHARED_PACK: &str = "models/en-ru-uk.tzf.gz";
const UZBEK_PACK: &str = "models/uz.tzf.gz";
struct Wizard {
    hwnd: HWND,
    motion: Motion,
    plan: Plan,
    download: u64,
    job: Option<Receiver<Progress>>,
    cancel: Arc<AtomicBool>,
    target: u32,
    current: f32,
    label: String,
    complete: Option<bool>,
    fault: Option<String>,
    last: Instant,
}
impl Wizard {
    fn new(hwnd: HWND, plan: Plan) -> Self {
        Self {
            hwnd,
            motion: Motion::new(),
            download: plan.download_size(),
            plan,
            job: None,
            cancel: Default::default(),
            target: 0,
            current: 0.,
            label: String::new(),
            complete: None,
            fault: None,
            last: Instant::now(),
        }
    }
    fn primary(&self) -> &'static str {
        if self.complete.is_some() {
            if self.plan.remove {
                "Close"
            } else {
                "Open ChimeKey"
            }
        } else if self.fault.is_some() {
            "Try again"
        } else if self.plan.remove {
            "Uninstall"
        } else if let Some(old) = &self.plan.previous {
            if old.version == VERSION {
                "Apply changes"
            } else {
                "Update"
            }
        } else {
            "Install"
        }
    }
    fn pack_text(&self) -> String {
        ASSETS
            .iter()
            .filter(|a| self.plan.packs.contains(a.name))
            .map(|a| a.label)
            .collect::<Vec<_>>()
            .join("   ·   ")
    }
    fn choose_packs(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            for (i, item) in ASSETS
                .iter()
                .enumerate()
                .filter(|(_, a)| !a.label.is_empty())
            {
                let active = self.plan.packs.contains(item.name);
                let flags = if active {
                    MF_CHECKED
                        | if self.plan.packs.len() == 1 {
                            MF_GRAYED
                        } else {
                            0
                        }
                } else {
                    0
                };
                let label = format!("{}    {:.1} MB", item.label, item.size as f64 / 1e6);
                AppendMenuW(menu, flags, PACK_BASE + i, wide(&label).as_ptr());
            }
            let mut point = POINT { x: 676, y: 324 };
            menu_anchor(self.hwnd, &mut point);
            let id = TrackPopupMenu(
                menu,
                TPM_RIGHTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                point.x,
                point.y,
                0,
                self.hwnd,
                null(),
            ) as usize;
            DestroyMenu(menu);
            if let Some(i) = id.checked_sub(PACK_BASE)
                && let Some(asset) = ASSETS.get(i)
            {
                if self.plan.packs.contains(asset.name) && self.plan.packs.len() > 1 {
                    self.plan.packs.remove(asset.name);
                } else {
                    self.plan.packs.insert(asset.name.into());
                }
            }
        }
    }

    fn close(&mut self, cx: &gpui::App) {
        if self.job.is_none() {
            cx.quit();
        } else if self.target < 77 {
            self.cancel.store(true, Ordering::Release);
            self.label = "Cancelling safely…".into();
        }
    }
    fn click(&mut self, id: usize, cx: &mut Context<Self>) {
        if id == CANCEL {
            self.close(cx);
            return;
        }
        if self.job.is_some() {
            return;
        }
        if id == ACTION && self.complete.is_some() {
            if !self.plan.remove
                && std::process::Command::new(self.plan.root.join("ChimeKey.exe"))
                    .current_dir(&self.plan.root)
                    .spawn()
                    .is_err()
            {
                message(
                    self.hwnd,
                    "Open ChimeKey from the installation folder.",
                    MB_ICONERROR,
                );
                return;
            }
            self.close(cx);
            return;
        }
        self.fault = None;
        match id {
            MENU => self.plan.links[0] = !self.plan.links[0],
            DESKTOP => self.plan.links[1] = !self.plan.links[1],
            STARTUP => self.plan.startup = !self.plan.startup,
            RESET => self.plan.reset = !self.plan.reset,
            BROWSE => match platform::browse(self.hwnd) {
                Ok(Some(path)) => self.plan.root = path,
                Err(e) => {
                    message(self.hwnd, &e.to_string(), MB_ICONERROR);
                }
                _ => {}
            },
            PACKS => {
                self.choose_packs();
                self.download = self.plan.download_size();
            }
            EN_RU | UZBEK | BOTH => {
                self.plan.packs.clear();
                if id != UZBEK {
                    self.plan.packs.insert(SHARED_PACK.into());
                }
                if id != EN_RU {
                    self.plan.packs.insert(UZBEK_PACK.into());
                }
                self.download = self.plan.download_size();
            }
            ACTION => {
                if self.plan.remove
                    && message(
                        self.hwnd,
                        "Remove ChimeKey and its installed speech packs?\n\nYour recordings, exported transcripts and other files will be kept.",
                        MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONWARNING,
                    ) != IDOK
                {
                    return;
                }
                self.target = 0;
                self.current = 0.;
                self.label = "Preparing…".into();
                self.cancel.store(false, Ordering::Release);
                let (tx, rx) = mpsc::channel();
                self.job = Some(rx);
                let plan = self.plan.clone();
                let flag = self.cancel.clone();
                std::thread::spawn(move || {
                    let result = plan.run(&tx, &flag).map_err(|err| format!("{err:#}"));
                    let _ = tx.send(Progress::Done(result));
                });
                self.last = Instant::now();
            }
            _ => {}
        }
        cx.notify();
    }
    fn tick(&mut self) {
        while let Some(rx) = self.job.as_ref() {
            match rx.try_recv() {
                Ok(Progress::Download(percent, pack, bytes, size)) => {
                    self.label = if self.cancel.load(Ordering::Acquire) {
                        "Cancelling safely…".into()
                    } else {
                        format!(
                            "Downloading {pack}  ·  {:.1} / {:.1} MB",
                            bytes as f64 / 1e6,
                            size as f64 / 1e6
                        )
                    };
                    self.target = percent;
                }
                Ok(Progress::Step(percent, label)) => {
                    self.label = label.into();
                    self.target = percent;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                result => {
                    self.job = None;
                    match result {
                        Ok(Progress::Done(Ok(clean))) => {
                            self.complete = Some(clean);
                            self.target = 100;
                        }
                        Ok(Progress::Done(Err(e))) => self.fault = Some(e),
                        _ => {
                            self.fault =
                                Some("Setup stopped unexpectedly. Check your installation.".into())
                        }
                    }
                    if self.fault.is_some() {
                        self.target = 0;
                        self.current = 0.;
                    }
                    break;
                }
            }
        }

        let elapsed = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        self.current += (self.target as f32 - self.current)
            * if self.motion.enabled {
                1. - (-elapsed * 19.).exp()
            } else {
                1.
            };
    }
}

impl Render for Wizard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.job.is_some() || self.complete.is_some() {
            self.tick();
        }
        let weak = cx.weak_entity();
        let ui = Kit::new(
            window,
            &self.motion,
            [WIDTH as f32, HEIGHT as f32],
            Rc::new(move |id, _, cx| {
                let _ = weak.update(cx, |v, cx| v.click(id, cx));
            }),
        );
        let remove = self.plan.remove;
        let done = self.complete.is_some() && self.current >= 99.5;
        let busy = self.job.is_some() || self.complete.is_some() && !done;
        if busy {
            window.request_animation_frame();
        }
        let color = if remove { RED } else { MINT };
        let (verb, hint) = if done {
            if remove {
                (
                    "Removed",
                    "Your exported transcripts are still where you saved them.",
                )
            } else {
                (
                    "Welcome to",
                    "Use the tray icon to get back to ChimeKey at any time.",
                )
            }
        } else if remove {
            (
                "Remove",
                "Only files installed by ChimeKey will be removed.",
            )
        } else if self.plan.previous.is_some() {
            (
                "Update",
                "Check your language packs and Windows preferences. Your files stay in place.",
            )
        } else {
            (
                "Set up",
                "Setup downloads your selection once. Speech recognition works offline.",
            )
        };
        let mut page = ui
            .root()
            .child(ui.brand(34., 16.))
            .child(
                ui.label(
                    [435., 20., 269., 38.],
                    format!(
                        "{}     /     v{}",
                        if remove { "Uninstall" } else { "Setup" },
                        VERSION
                    ),
                    14.,
                    MUTED,
                    NORMAL,
                )
                .justify_end(),
            )
            .child(ui.area([36., 76., 668., 1.]).bg(rgb(LINE)))
            .child(ui.title(
                82.,
                verb,
                if remove && !done {
                    "ChimeKey?"
                } else {
                    "ChimeKey"
                },
                color,
            ))
            .child(ui.wave([553., 89., 149., 53.], 23, 0.96, self.current * 0.08, color))
            .child(ui.label([36., 140., 668., 32.], hint, 14.5, MUTED, NORMAL))
            .child(ui.panel([36., 184., 668., 272.]));
        if busy || done {
            if done {
                page = page.child(ui.icon([350., 198., 40., 40.], "\u{e73e}", color));
            }
            let label = if done {
                if remove {
                    "ChimeKey was removed"
                } else {
                    "ChimeKey is ready"
                }
            } else {
                &self.label
            };
            page = page
                .child(
                    ui.label([60., 239., 620., 42.], label.to_owned(), 23., INK, BOLD)
                        .justify_center(),
                )
                .child(ui.area([122., 310., 496., 9.]).rounded_full().bg(rgb(LINE)))
                .child(
                    ui.area([122., 310., 4.96 * self.current, 9.])
                        .rounded_full()
                        .bg(rgb(color)),
                )
                .child(
                    ui.label(
                        [50., 344., 640., 35.],
                        if done && self.complete == Some(false) {
                            "Some files were left in place. Check the installation folder.".into()
                        } else {
                            format!("{:.0}%", self.current)
                        },
                        15.,
                        MUTED,
                        NORMAL,
                    )
                    .justify_center(),
                );
        } else {
            let folder = self.plan.root.to_string_lossy().into_owned();
            let change = !remove && self.plan.previous.is_none();
            page = page
                .child(ui.label(
                    [56., 198., 450., 24.],
                    "Installation folder",
                    15.,
                    INK,
                    BOLD,
                ))
                .child(
                    ui.label(
                        [56., 226., if change { 474. } else { 620. }, 25.],
                        folder,
                        14.,
                        MUTED,
                        NORMAL,
                    )
                    .overflow_hidden()
                    .text_ellipsis_middle(),
                )
                .child(ui.area([56., 263., 628., 1.]).bg(rgb(LINE)))
                .child(ui.area([56., 343., 628., 1.]).bg(rgb(LINE)));
            if change {
                page = page.child(ui.button(
                    BROWSE,
                    [554., 202., 124., 42.],
                    "",
                    "Change…",
                    Style::Neutral,
                    true,
                ));
            }
            if remove {
                page = page
                    .child(ui.label([56., 271., 620., 28.], "What will change", 15., INK, BOLD))
                    .child(ui.label(
                        [56., 299., 620., 30.],
                        "ChimeKey will remove its speech packs, shortcuts and startup entry.",
                        14.,
                        MUTED,
                        NORMAL,
                    ))
                    .child(ui.label(
                        [56., 355., 620., 30.],
                        "Your own files and saved transcripts will stay in place.",
                        14.,
                        MUTED,
                        NORMAL,
                    ))
                    .child(ui.toggle(
                        RESET,
                        [56., 392., 476., 40.],
                        "Also remove my auto-update preference",
                        self.plan.reset,
                        true,
                    ));
            } else {
                let direct = ASSETS
                    .iter()
                    .filter(|a| !a.label.is_empty())
                    .map(|a| a.name)
                    .eq([SHARED_PACK, UZBEK_PACK]);
                page = page.child(ui.label([56., 278., 236., 24.], "Speech packs", 15., INK, BOLD));
                if direct {
                    let caption = if self.download == 0 {
                        "Already downloaded".to_owned()
                    } else {
                        format!("{:.1} MB to download", self.download as f64 / 1e6)
                    };
                    page =
                        page.child(ui.label([56., 304., 220., 25.], caption, 14., MUTED, NORMAL));
                    let active = if self.plan.packs.len() == 2 {
                        BOTH
                    } else if self.plan.packs.contains(UZBEK_PACK) {
                        UZBEK
                    } else {
                        EN_RU
                    };
                    for (id, title, x, width) in [
                        (EN_RU, "English + Russian", 284., 174.),
                        (UZBEK, "Uzbek", 466., 108.),
                        (BOTH, "Both", 582., 96.),
                    ] {
                        let button = ui.button(
                            id,
                            [x, 282., width, 42.],
                            if active == id { "\u{e73e}" } else { "" },
                            title,
                            if active == id {
                                Style::Tab(true)
                            } else {
                                Style::Neutral
                            },
                            true,
                        );
                        page = page.child(if active == id {
                            button.bg(rgb(0x20423f)).border_color(rgb(0x346d62))
                        } else {
                            button
                        });
                    }
                } else {
                    page = page
                        .child(
                            ui.label([56., 304., 470., 25.], self.pack_text(), 14., MUTED, NORMAL)
                                .overflow_hidden()
                                .text_ellipsis(),
                        )
                        .child(ui.button(
                            PACKS,
                            [554., 282., 124., 42.],
                            "",
                            "Choose…",
                            Style::Neutral,
                            true,
                        ));
                }
                page = page
                    .child(ui.label(
                        [56., 358., 450., 24.],
                        "Windows preferences",
                        15.,
                        INK,
                        BOLD,
                    ))
                    .child(ui.toggle(
                        MENU,
                        [56., 392., 163., 40.],
                        "Start menu",
                        self.plan.links[0],
                        true,
                    ))
                    .child(ui.toggle(
                        DESKTOP,
                        [236., 392., 196., 40.],
                        "Desktop shortcut",
                        self.plan.links[1],
                        true,
                    ))
                    .child(ui.toggle(
                        STARTUP,
                        [458., 392., 216., 40.],
                        "Start with Windows",
                        self.plan.startup,
                        true,
                    ));
            }
        }
        if let Some(error) = &self.fault {
            page = page.child(
                ui.area([36., 465., 342., 96.])
                    .id("fault")
                    .overflow_y_scroll()
                    .text_size(ui.p(13.))
                    .text_color(rgb(RED))
                    .child(error.clone()),
            );
        } else if !done && !busy {
            page = page
                .child(ui.label(
                    [36., 490., 340., 26.],
                    if remove {
                        "Uninstall for this user"
                    } else {
                        "Installation size"
                    },
                    15.,
                    INK,
                    BOLD,
                ))
                .child(ui.label(
                    [36., 517., 342., 24.],
                    if remove {
                        "No changes to other Windows accounts".into()
                    } else {
                        format!(
                            "{:.1} MB on disk   ·   Administrator required",
                            self.plan.size() as f64 / 1e6
                        )
                    },
                    12.5,
                    MUTED,
                    NORMAL,
                ));
        }
        if !busy {
            page = page.child(ui.button(
                ACTION,
                [526., 491., 178., 48.],
                "",
                self.primary(),
                if remove && !done {
                    Style::Danger
                } else {
                    Style::Main
                },
                true,
            ));
        }
        if (!done || !remove) && (!busy || self.target < 77) {
            let style = if busy {
                Style::Tab(false)
            } else if done {
                Style::Quiet
            } else {
                Style::Neutral
            };
            page = page.child(ui.button(
                CANCEL,
                [if busy { 578. } else { 390. }, 491., 124., 48.],
                "",
                if done { "Done" } else { "Cancel" },
                style,
                !busy || !self.cancel.load(Ordering::Acquire),
            ));
        }
        page
    }
}

pub fn run(plan: Plan) -> Result<()> {
    let app = application().map_err(anyhow::Error::msg)?;
    let failure = Rc::new(RefCell::new(None));
    let errors = failure.clone();
    app.run(move |cx| {
        let title = if plan.remove {
            "Uninstall ChimeKey"
        } else {
            "ChimeKey Setup"
        };
        let open = cx.open_window(
            options(cx, title, WIDTH as f32, HEIGHT as f32),
            move |w, cx| {
                let handle = hwnd(w);
                place(handle, WIDTH as f32, HEIGHT as f32);
                w.bounds_changed(cx);
                let view = cx.new(|_| Wizard::new(handle, plan));
                let weak = view.downgrade();
                w.on_window_should_close(cx, move |_, cx| {
                    let _ = weak.update(cx, |v, cx| {
                        v.close(cx);
                        cx.notify();
                    });
                    false
                });
                view
            },
        );
        cx.spawn(async move |cx| {
            let result = open.await.and_then(|view| {
                view.update(cx, |_, win, _| unsafe {
                    ShowWindow(hwnd(win), SW_SHOW);
                    SetForegroundWindow(hwnd(win));
                    win.refresh();
                })
            });
            if let Err(e) = result {
                *errors.borrow_mut() = Some(e);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    if let Some(e) = failure.take() {
        return Err(e);
    }
    Ok(())
}

#[cfg(all(test, feature = "preview", feature = "bundle"))]
#[test]
#[ignore = "Render hidden GPUI windows to local PNG files"]
fn render_setup() {
    let completed = Rc::new(std::cell::Cell::new(false));
    let flag = completed.clone();
    application().unwrap().run(move |cx| {
        let open = cx.open_window(options(cx, "Setup preview", 740., 574.), |win, cx| {
            let h = hwnd(win);
            place(h, 740., 574.);
            let mut plan = Plan::new(crate::engine::Locations::current().unwrap(), false).unwrap();
            plan.previous = None;
            plan.portable = false;
            plan.root = r"C:\Program Files\ChimeKey".into();
            plan.links = [true, false];
            plan.startup = false;
            plan.packs = [SHARED_PACK.to_owned()].into_iter().collect();
            cx.new(|_| Wizard::new(h, plan))
        });
        cx.spawn(async move |cx| {
            let view = open.await.unwrap();
            cx.background_executor()
                .timer(std::time::Duration::from_millis(220))
                .await;
            capture(view, cx, "../docs/setup.png");
            if [SHARED_PACK, UZBEK_PACK]
                .iter()
                .all(|name| ASSETS.iter().any(|a| a.name == *name))
            {
                view.update(cx, |v, _, cx| {
                    let first = v.download;
                    assert!(first > 0);
                    v.click(UZBEK, cx);
                    let second = v.download;
                    assert_eq!(v.plan.packs.len(), 1);
                    assert!(v.plan.packs.contains(UZBEK_PACK));
                    v.click(BOTH, cx);
                    assert_eq!(v.download, first + second);
                    assert_eq!(v.plan.packs.len(), 2);
                    v.click(EN_RU, cx);
                    assert_eq!(v.download, first);
                })
                .unwrap();
            }
            view.update(cx, |v, _, cx| {
                v.plan.remove = true;
                cx.notify();
            })
            .unwrap();
            capture(view, cx, "../docs/uninstall.png");
            flag.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(completed.get());
}
