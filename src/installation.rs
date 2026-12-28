//! Only a setup-managed copy participates in Windows Installed Apps.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

pub const ARP: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ChimeKey";
pub const RECEIPT: &str = "ChimeKeyReceipt";
pub const REQUEST_EXIT: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 4;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub location: PathBuf,
    pub version: String,
    pub files: BTreeMap<String, String>,
    pub shortcuts: [bool; 2],
}
