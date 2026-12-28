//! Draw the real GPUI scene without showing windows, recording, or binding keys.
use super::*;
#[test]
#[ignore = "Render GPUI scenes to PNG on Windows"]
fn render_readme() {
    let completed = Rc::new(std::cell::Cell::new(false));
    let flag = completed.clone();
    application().unwrap().run(move |cx| {
        let open = cx.open_window(
            kit::options(cx, "Preview", WIDTH as f32, HEIGHT as f32),
            |w, cx| {
                let host = kit::hwnd(w);
                kit::place(host, WIDTH as f32, HEIGHT as f32);
                w.bounds_changed(cx);
                let app = App::new(host, null_mut());
                assert!(
                    !app.choices.is_empty(),
                    "Install the English pack before rendering."
                );
                unsafe {
                    let menu = tray::build_menu(&app);
                    assert!(!menu.is_null());
                    for command in [DICTATE, MEETING, IMPORT, SETTINGS, STARTUP, CHECK, ABOUT] {
                        assert_eq!(
                            GetMenuState(menu, command as u32, MF_BYCOMMAND)
                                & (MF_GRAYED | MF_DISABLED),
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
                }
                APP.set(Some(app));
                cx.new(|_| Screen::new())
            },
        );
        cx.spawn(async move |cx| {
            let view = open.await.unwrap();
            cx.background_executor()
                .timer(Duration::from_millis(260))
                .await;
            capture(view, cx, "docs/chimekey.png");
            APP.with_borrow_mut(|s| {
                s.as_mut()
                    .unwrap()
                    .status("Mic unavailable (0x80070057).", true)
            });
            capture(view, cx, "target/microphone-error.png");
            APP.with_borrow_mut(|s| {
                let app = s.as_mut().unwrap();
                app.awaiting_permission = true;
                unsafe {
                    let menu = tray::build_menu(app);
                    assert!(!menu.is_null());
                    for command in [DICTATE, MEETING, IMPORT, SETTINGS, STARTUP, CHECK, ABOUT] {
                        assert_ne!(
                            GetMenuState(menu, command as u32, MF_BYCOMMAND)
                                & (MF_GRAYED | MF_DISABLED),
                            0
                        );
                    }
                    DestroyMenu(menu);
                }
                app.permission_result(true);
                assert!(!app.awaiting_permission && !app.error && app.active.is_none());
                app.awaiting_permission = true;
                app.permission_result(false);
                assert_eq!(app.sound_error, Some(true));
                assert!(!app.awaiting_permission && app.active.is_none());
            });
            capture(view, cx, "target/microphone-permission.png");
            APP.with_borrow_mut(|s| s.as_mut().unwrap().action(MEETING));
            view.update(cx, |v, _, _| v.motion.enabled = false).unwrap();
            capture(view, cx, "target/meeting.png");
            APP.with_borrow_mut(|s| s.as_mut().unwrap().action(SETTINGS));
            capture(view, cx, "target/settings.png");
            APP.with_borrow_mut(|s| s.as_mut().unwrap().action(ABOUT));
            capture(view, cx, "target/about.png");
            APP.take();
            flag.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(completed.get());
}
