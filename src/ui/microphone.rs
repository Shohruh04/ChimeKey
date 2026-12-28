//! Request Windows consent from the UI thread, only in response to a mic action.
//! Unpackaged desktop applications may only get a shared privacy switch.
use super::*;
use ::windows::{
    Devices::Enumeration::{DeviceAccessInformation, DeviceAccessStatus as Device, DeviceClass},
    Security::Authorization::AppCapabilityAccess::{
        AppCapability, AppCapabilityAccessStatus as Capability,
    },
    core::HSTRING,
};

pub(super) const RESULT: u32 = WM_APP + 6;

#[derive(PartialEq, Debug)]
enum Decision {
    Open,
    Prompt,
    Settings,
}

fn decide(device: Option<Device>, cap: Option<Capability>) -> Decision {
    if matches!(device, Some(Device::DeniedBySystem | Device::DeniedByUser))
        || matches!(
            cap,
            Some(Capability::DeniedBySystem | Capability::DeniedByUser)
        )
    {
        Decision::Settings
    } else if cap == Some(Capability::UserPromptRequired) {
        Decision::Prompt
    } else {
        // A capability query can itself be unavailable to a Win32 program.
        // Only Windows' audio client can decide access in that case.
        Decision::Open
    }
}

impl App {
    pub(super) fn check_microphone(&mut self) -> bool {
        let device = DeviceAccessInformation::CreateFromDeviceClass(DeviceClass::AudioCapture)
            .and_then(|info| info.CurrentStatus())
            .ok();
        let capability = AppCapability::Create(&HSTRING::from("microphone")).ok();
        let status = capability.as_ref().and_then(|cap| cap.CheckAccess().ok());
        match decide(device, status) {
            Decision::Open => true,
            Decision::Settings => {
                self.mic_settings_prompt();
                false
            }
            Decision::Prompt => {
                tray::show(self.hwnd);
                let Some(request) = capability.and_then(|cap| cap.RequestAccessAsync().ok()) else {
                    self.mic_settings_prompt();
                    return false;
                };
                self.awaiting_permission = true;
                self.status("Waiting for Windows microphone permission…", false);
                self.controls();
                let session = self.session;
                GUI.with_borrow(|ctx| {
                    if let Some(cx) = ctx {
                        cx.spawn(async move |_| {
                            let allowed = matches!(request.await, Ok(Capability::Allowed));
                            unsafe {
                                PostMessageW(session, RESULT, allowed as usize, 0);
                            }
                        })
                        .detach();
                    }
                });
                false
            }
        }
    }
    pub(super) fn permission_result(&mut self, granted: bool) {
        if !self.awaiting_permission {
            return;
        }
        self.awaiting_permission = false;
        if granted {
            // The target or the pressed shortcut could have changed during consent.
            self.status(
                "Microphone access granted. Start again when you’re ready.",
                false,
            );
        } else {
            self.status(
                "Mic access denied. Review your Windows microphone settings.",
                true,
            );
        }
        self.controls();
    }
    pub(super) fn mic_settings_prompt(&mut self) {
        self.status(
            "Mic access denied. Review your Windows microphone settings.",
            true,
        );
        self.controls();
        tray::show(self.hwnd);
        if msg(
            self.hwnd,
            "ChimeKey needs your microphone to transcribe your voice.\n\nOpen Windows microphone settings? Turn on Microphone access and Let desktop apps access your microphone, then try again. If your organization controls these settings, contact your administrator.\n\nYou can still use Import WAV without a microphone.",
            MB_ICONINFORMATION | MB_YESNO | MB_DEFBUTTON2,
        ) == IDYES
        {
            self.action(PRIVACY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_decisions_respect_denial_and_desktop_apps() {
        assert_eq!(decide(Some(Device::Allowed), None), Decision::Open);
        assert_eq!(
            decide(None, Some(Capability::NotDeclaredByApp)),
            Decision::Open
        );
        assert_eq!(
            decide(None, Some(Capability::UserPromptRequired)),
            Decision::Prompt
        );
        assert_eq!(
            decide(
                Some(Device::DeniedByUser),
                Some(Capability::UserPromptRequired)
            ),
            Decision::Settings
        );
        assert_eq!(
            decide(None, Some(Capability::DeniedBySystem)),
            Decision::Settings
        );
        assert_eq!(
            decide(Some(Device::DeniedBySystem), Some(Capability::Allowed)),
            Decision::Settings
        );
    }
}
