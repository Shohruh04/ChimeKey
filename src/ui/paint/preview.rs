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
                let mut app = App::new(host, null_mut());
                app.tray_ready = true;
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
                let app = s.as_mut().unwrap();
                assert!(app.choices.iter().all(|l| l.code != "uk"));
                app.draft = "The meeting starts at nine.".into();
                app.action(LANGUAGE);
                assert!(app.language_menu.is_some());
            });
            cx.background_executor()
                .timer(Duration::from_millis(160))
                .await;
            capture(view, cx, "target/language-menu.png");
            APP.with_borrow_mut(|s| {
                let app = s.as_mut().unwrap();
                let initial = app.selected;
                app.language_key("down");
                app.language_key("escape");
                assert!(app.language_menu.is_none());
                assert_eq!(app.selected, initial);
                app.action(LANGUAGE);
                app.action(DISMISS_LANGUAGE);
                assert!(app.language_menu.is_none());
                if let Some(ru) = app.choices.iter().position(|l| l.code == "ru") {
                    app.action(LANGUAGE);
                    app.action(FIRST_LANGUAGE + ru);
                    assert_eq!(app.selected, ru);
                    assert!(app.language_menu.is_none());
                }
                if app.choices.iter().any(|l| l.code == "uz-Latn") {
                    app.action(LANGUAGE);
                    app.action(language::UZBEK_ROW);
                    assert_eq!(app.choices[app.selected].code, "uz-Latn");
                    app.action(LANGUAGE);
                    app.language_key("right");
                    app.language_key("enter");
                    assert_eq!(app.choices[app.selected].code, "uz-Cyrl");
                    assert!(app.language_menu.is_none());
                }
                assert_eq!(app.draft.as_ref(), "The meeting starts at nine.");
                app.select_language(initial);
                app.draft = Default::default();
            });
            APP.with_borrow_mut(|s| {
                s.as_mut()
                    .unwrap()
                    .status("Mic unavailable (0x80070057).", true)
            });
            capture(view, cx, "target/microphone-error.png");
            APP.with_borrow_mut(|s| s.as_mut().unwrap().action(AUDIO_HELP));
            cx.background_executor()
                .timer(Duration::from_millis(190))
                .await;
            capture(view, cx, "target/audio-help.png");
            APP.with_borrow_mut(|s| {
                let app = s.as_mut().unwrap();
                app.draft = "Keep this draft.".into();
                app.preview_device_result(Err("Mic access denied.".into()));
                assert!(app.audio_guide.is_some() && app.sound_error == Some(true));
                app.preview_device_result(Ok(()));
                assert!(app.audio_guide.is_none());
                assert!(app.active.is_none() && app.sound_error.is_none() && !app.error);
                assert_eq!(app.draft.as_ref(), "Keep this draft.");
                app.draft = Default::default();
            });
            // A native picker runs a nested Win32 loop. Simulate a paint and
            // a second command during the operation, without opening a dialog.
            APP.with_borrow_mut(|s| {
                s.as_mut().unwrap().native(
                    |_| {
                        APP.with(|cell| {
                            assert!(cell.try_borrow().unwrap().is_some());
                            assert!(cell.try_borrow_mut().is_err());
                        });
                        5
                    },
                    |app, code| app.audio_guide = Some(dialog::Guide::new(false, code)),
                );
            });
            dialog::run_pending();
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            capture(view, cx, "target/sound-guide.png");
            APP.with_borrow_mut(|s| {
                let app = s.as_mut().unwrap();
                app.action(MEETING);
                assert!(!app.meeting);
                app.action(CLOSE_GUIDE);
                assert!(app.audio_guide.is_none());
                app.audio_guide = Some(dialog::Guide::new(true, 31));
            });
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            capture(view, cx, "target/privacy-guide.png");
            APP.with_borrow_mut(|s| s.as_mut().unwrap().action(CLOSE_GUIDE));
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
