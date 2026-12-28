use std::{marker::PhantomData, rc::Rc, time::Duration};
use windows::Win32::{
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    },
    UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern,
        UIA_EditControlTypeId, UIA_ValuePatternId,
    },
};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::*, WindowsAndMessaging::GetForegroundWindow,
};

pub struct Apartment(PhantomData<Rc<()>>);
impl Apartment {
    pub fn enter() -> windows_core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self(PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub fn down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

pub struct Target {
    automation: IUIAutomation,
    element: IUIAutomationElement,
    window: usize,
}

fn editable(field: &IUIAutomationElement) -> bool {
    unsafe {
        field.CurrentControlType().ok() == Some(UIA_EditControlTypeId)
            && field.CurrentIsPassword().is_ok_and(|p| !p.as_bool())
            && field.CurrentHasKeyboardFocus().is_ok_and(|f| f.as_bool())
            && field
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|p| p.CurrentIsReadOnly())
                .is_ok_and(|p| !p.as_bool())
    }
}

impl Target {
    // Keep automation objects on the worker's COM apartment. Never read field text.
    pub fn inspect(window: usize) -> Result<Option<Self>, String> {
        unsafe {
            let Ok(automation): windows_core::Result<IUIAutomation> =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            else {
                return Ok(None);
            };
            let Ok(element) = automation.GetFocusedElement() else {
                return Ok(None);
            };
            if element.CurrentIsPassword().is_ok_and(|p| p.as_bool()) {
                return Err("Dictation is disabled in password fields.".into());
            }
            if window == 0 || window != GetForegroundWindow() as usize || !editable(&element) {
                return Ok(None);
            }
            Ok(Some(Self {
                automation,
                element,
                window,
            }))
        }
    }

    pub fn insert(&self, text: &str, cancelled: impl Fn() -> bool) -> &'static str {
        const DRAFT: &str = "Target changed or unavailable. Copy your draft from ChimeKey.";
        if text.is_empty() || text.chars().any(char::is_control) || text.len() > 8000 {
            return DRAFT;
        }
        let inputs: Vec<_> = text
            .encode_utf16()
            .flat_map(|unit| {
                [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(move |flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wScan: unit,
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                })
            })
            .collect();
        let modified = || {
            [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, VK_SPACE]
                .into_iter()
                .any(down)
        };
        for _ in 0..25 {
            if cancelled() || !modified() {
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        unsafe {
            if cancelled() || GetForegroundWindow() as usize != self.window {
                return DRAFT;
            }
            let Ok(current) = self.automation.GetFocusedElement() else {
                return DRAFT;
            };
            if !self
                .automation
                .CompareElements(&self.element, &current)
                .is_ok_and(|x| x.as_bool())
                || !editable(&current)
                || modified()
                || cancelled()
                || GetForegroundWindow() as usize != self.window
            {
                return DRAFT;
            }
            let count = SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            );
            if count as usize == inputs.len() {
                "Text sent to the focused field."
            } else if count == 0 {
                DRAFT
            } else {
                "Only part of the draft was sent. Check the field before copying."
            }
        }
    }
}
