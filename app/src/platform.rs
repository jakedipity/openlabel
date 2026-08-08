//! Platform bridge. On Android these call the JNI shim in `openlabel_core::android`;
//! on the host they are stubs so the app runs as a hardware-free render-preview loop.
//!
//! Blocking Bluetooth work runs on a dedicated OS thread (never the UI thread); the UI
//! drains the result through [`take_op_status`], which the render loop polls.

use std::path::PathBuf;
use std::sync::Mutex;

use openlabel_core::DeviceInfo;

/// Result of the most recent background Bluetooth operation, for the UI to display.
static OP_STATUS: Mutex<Option<String>> = Mutex::new(None);

fn set_status(message: String) {
    if let Ok(mut slot) = OP_STATUS.lock() {
        *slot = Some(message);
    }
}

/// Returns and clears the latest background-operation status line, if any.
pub fn take_op_status() -> Option<String> {
    OP_STATUS.lock().ok().and_then(|mut slot| slot.take())
}

/// Renders + prints `bitmap` to `mac` on a background thread with the given options.
pub fn start_print(mac: String, bitmap: Vec<u8>, options: openlabel_core::PrintOptions) {
    std::thread::spawn(move || {
        let message = match connect_and_print(&mac, &bitmap, &options) {
            Ok(status) => format!("Printed. {status}"),
            Err(error) => format!("Print failed: {error}"),
        };
        set_status(message);
    });
}

/// Fetches printer status on a background thread.
pub fn start_status_check(mac: String) {
    std::thread::spawn(move || {
        let message = match connect_and_status(&mac) {
            Ok(status) => format!("Printer OK: {status}"),
            Err(error) => format!("Status failed: {error}"),
        };
        set_status(message);
    });
}

/// Opens (or reuses) the persistent connection to `mac` on a background thread, so the
/// printer shows as connected before any operation.
pub fn start_connect(mac: String) {
    std::thread::spawn(move || {
        let message = match open_connection(&mac) {
            Ok(()) => "Connected.".to_owned(),
            Err(error) => format!("Connect failed: {error}"),
        };
        set_status(message);
    });
}

/// Initiates system pairing with `mac` on a background thread. The OS shows the pairing
/// prompt; once bonded the device appears in [`list_devices`].
pub fn start_pair(mac: String) {
    std::thread::spawn(move || {
        let message = match pair(&mac) {
            Ok(true) => "Pairing started — accept the system prompt, then Refresh.".to_owned(),
            Ok(false) => "Could not start pairing.".to_owned(),
            Err(error) => format!("Pair failed: {error}"),
        };
        set_status(message);
    });
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use openlabel_core::android;

    pub fn cache_base() -> PathBuf {
        android::cache_dir()
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir())
    }

    pub fn list_devices() -> Vec<DeviceInfo> {
        android::list_bonded_devices().unwrap_or_default()
    }

    pub fn start_discovery() {
        let _ = android::start_discovery();
    }

    pub fn discovered_devices() -> Vec<DeviceInfo> {
        android::discovered_devices().unwrap_or_default()
    }

    pub(super) fn pair(mac: &str) -> openlabel_core::Result<bool> {
        android::pair(mac)
    }

    pub(super) fn open_connection(mac: &str) -> openlabel_core::Result<()> {
        android::connect(mac).map(|_| ())
    }

    pub fn disconnect() {
        let _ = android::disconnect();
    }

    pub fn request_pick_svg() {
        let _ = android::pick_svg();
    }

    pub fn take_picked_svg_path() -> Option<String> {
        android::take_picked_svg_path()
    }

    pub(super) fn connect_and_print(
        mac: &str,
        bitmap: &[u8],
        options: &openlabel_core::PrintOptions,
    ) -> openlabel_core::Result<openlabel_core::PrinterStatus> {
        let transport = android::connect(mac)?;
        openlabel_core::print_label(transport, bitmap, options)
    }

    pub(super) fn connect_and_status(
        mac: &str,
    ) -> openlabel_core::Result<openlabel_core::PrinterStatus> {
        let transport = android::connect(mac)?;
        openlabel_core::fetch_status(transport)
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::*;

    static PICK_PENDING: Mutex<bool> = Mutex::new(false);

    pub fn cache_base() -> PathBuf {
        std::env::temp_dir()
    }

    /// No bonded devices off-device; the host build is a render-preview loop only.
    pub fn list_devices() -> Vec<DeviceInfo> {
        Vec::new()
    }

    pub fn start_discovery() {}

    pub fn discovered_devices() -> Vec<DeviceInfo> {
        Vec::new()
    }

    pub(super) fn pair(_mac: &str) -> openlabel_core::Result<bool> {
        Err(openlabel_core::Error::Transport(
            "pairing requires a physical device".to_owned(),
        ))
    }

    pub(super) fn open_connection(_mac: &str) -> openlabel_core::Result<()> {
        Ok(())
    }

    pub fn disconnect() {}

    /// Off-device, "picking" resolves to the bundled sample fixture so the preview
    /// path can be exercised without SAF.
    pub fn request_pick_svg() {
        if let Ok(mut pending) = PICK_PENDING.lock() {
            *pending = true;
        }
    }

    pub fn take_picked_svg_path() -> Option<String> {
        let mut pending = PICK_PENDING.lock().ok()?;
        if *pending {
            *pending = false;
            Some(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/test/sample.svg").to_owned())
        } else {
            None
        }
    }

    pub(super) fn connect_and_print(
        _mac: &str,
        _bitmap: &[u8],
        _options: &openlabel_core::PrintOptions,
    ) -> openlabel_core::Result<openlabel_core::PrinterStatus> {
        Err(openlabel_core::Error::Transport(
            "printing requires a physical device".to_owned(),
        ))
    }

    pub(super) fn connect_and_status(
        _mac: &str,
    ) -> openlabel_core::Result<openlabel_core::PrinterStatus> {
        Err(openlabel_core::Error::Transport(
            "status requires a physical device".to_owned(),
        ))
    }
}

pub use imp::{
    cache_base, disconnect, discovered_devices, list_devices, request_pick_svg, start_discovery,
    take_picked_svg_path,
};
use imp::{connect_and_print, connect_and_status, open_connection, pair};
