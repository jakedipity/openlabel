//! The set of Bluetooth devices confirmed to be printers.
//!
//! Android's bonded-device list holds every device the phone has ever paired with, so it is
//! not a printer list. A device joins this set only once a connection to it has completed a
//! printer-protocol status exchange (see [`crate::platform::start_connect`]), recorded by
//! [`remember`]. The Printers screen shows bonded devices in this set; the rest are offered
//! separately as candidates to try.
//!
//! The set is persisted as `printers.json`, a `{ "version": 1, "macs": [...] }` file. An
//! unreadable or unknown-version file reads as empty.

use std::io;
use std::path::PathBuf;

use dioxus::prelude::WritableExt;
use openlabel_core::DeviceInfo;
use serde::{Deserialize, Serialize};

use crate::platform;
use crate::state::AppState;

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct StoredFile {
    version: u32,
    macs: Vec<String>,
}

fn path() -> PathBuf {
    platform::cache_base().join("printers.json")
}

/// The addresses of every confirmed printer.
#[must_use]
pub fn verified() -> Vec<String> {
    let Ok(json) = std::fs::read_to_string(path()) else {
        return Vec::new();
    };
    match serde_json::from_str::<StoredFile>(&json) {
        Ok(file) if file.version == VERSION => file.macs,
        _ => Vec::new(),
    }
}

/// Records `mac` as a confirmed printer. Recording a known address is a no-op.
pub fn remember(mac: &str) -> io::Result<()> {
    let mut macs = verified();
    if macs.iter().any(|known| known == mac) {
        return Ok(());
    }
    macs.push(mac.to_owned());
    let file = StoredFile {
        version: VERSION,
        macs,
    };
    let json = serde_json::to_string_pretty(&file)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, json)
}

/// Keeps the confirmed printers among `bonded`, in the original order.
fn only_printers(bonded: Vec<DeviceInfo>, verified: &[String]) -> Vec<DeviceInfo> {
    bonded
        .into_iter()
        .filter(|device| verified.contains(&device.mac))
        .collect()
}

/// The scanned devices that are not already confirmed printers. A scan reports everything in
/// range, including printers that have been added, which are listed on their own.
#[must_use]
pub fn addable(discovered: &[DeviceInfo], added: &[DeviceInfo]) -> Vec<DeviceInfo> {
    discovered
        .iter()
        .filter(|found| !added.iter().any(|printer| printer.mac == found.mac))
        .cloned()
        .collect()
}

/// Re-reads the bonded devices and narrows them to the confirmed printers in
/// [`AppState::devices`].
pub fn refresh(state: &AppState) {
    let mut devices = state.devices;
    devices.set(only_printers(platform::list_devices(), &verified()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, mac: &str) -> DeviceInfo {
        DeviceInfo {
            name: name.to_owned(),
            mac: mac.to_owned(),
        }
    }

    #[test]
    fn only_printers_drops_bonded_devices_that_were_never_confirmed() {
        let bonded = vec![
            device("Headphones", "aa"),
            device("P21", "bb"),
            device("Car", "cc"),
        ];
        let printers = only_printers(bonded, &["bb".to_owned(), "zz".to_owned()]);
        assert_eq!(printers, vec![device("P21", "bb")]);
    }

    #[test]
    fn addable_excludes_printers_that_were_already_added() {
        let discovered = vec![device("P21", "bb"), device("Speaker", "aa")];
        let added = vec![device("P21", "bb")];
        assert_eq!(addable(&discovered, &added), vec![device("Speaker", "aa")]);
        assert!(addable(&discovered, &discovered).is_empty());
        assert_eq!(addable(&discovered, &[]), discovered);
    }

    #[test]
    fn remember_is_idempotent_and_round_trips() {
        let mac = "openlabel-test-printer";
        remember(mac).expect("remember");
        remember(mac).expect("remember again");
        assert_eq!(verified().iter().filter(|known| *known == mac).count(), 1);
    }
}
