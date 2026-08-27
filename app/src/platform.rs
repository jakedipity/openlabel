//! Platform bridge. On Android these call the JNI shim in `openlabel_core::android`;
//! on the host they are stubs so the app runs as a hardware-free preview.
//!
//! Blocking Bluetooth work runs on dedicated OS threads (never the UI thread) and reports
//! back through an ordered [`OpEvent`] queue that the root poll loop drains via
//! [`drain_events`]. Foreground reads (bonded/discovered device lists) are quick JNI calls
//! made directly.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

use openlabel_core::{DeviceInfo, PrintJob, PrinterModel};

use crate::state::{Battery, Diagnostics};

/// Result of a background operation, applied to [`crate::state::AppState`] in arrival
/// order by the root poll loop.
pub enum OpEvent {
    /// A connection was established and the printer answered with its first readings. The
    /// exchange that proves the device is a printer is the same one that produces them, so a
    /// fresh connection never lands without status.
    Connected {
        mac: String,
        diagnostics: Diagnostics,
    },
    ConnectFailed(String),
    Diagnostics(Diagnostics),
    DiagnosticsFailed(String),
    Printed,
    PrintFailed(String),
    AddPrinterFailed(String),
    /// The composed design rendered to its preview PNG + packed print payload, tagged with
    /// the render generation it was requested at.
    LabelRendered {
        generation: u64,
        preview_png: Vec<u8>,
        bitmap: Vec<u8>,
    },
    LabelFailed(String),
}

static EVENTS: Mutex<VecDeque<OpEvent>> = Mutex::new(VecDeque::new());

fn push(event: OpEvent) {
    if let Ok(mut queue) = EVENTS.lock() {
        queue.push_back(event);
    }
}

/// Drains all pending background-operation events in arrival order.
pub fn drain_events() -> Vec<OpEvent> {
    EVENTS
        .lock()
        .map(|mut queue| queue.drain(..).collect())
        .unwrap_or_default()
}

/// Opens (or reuses) the persistent connection to `mac` on a background thread and reads the
/// printer's status. The read doubles as proof the device speaks the printer protocol: one
/// that is not a printer fails here rather than reporting a connection.
pub fn start_connect(mac: String, model: PrinterModel) {
    std::thread::spawn(move || {
        push(match connect_and_diagnostics(&mac, model) {
            Ok(diagnostics) => OpEvent::Connected { mac, diagnostics },
            Err(error) => OpEvent::ConnectFailed(error.to_string()),
        });
    });
}

/// Fetches printer status and battery on a background thread.
pub fn start_diagnostics(mac: String, model: PrinterModel) {
    std::thread::spawn(move || {
        push(match connect_and_diagnostics(&mac, model) {
            Ok(diagnostics) => OpEvent::Diagnostics(diagnostics),
            Err(error) => OpEvent::DiagnosticsFailed(error.to_string()),
        });
    });
}

/// Renders + prints `bitmap` to `mac` on a background thread with the given options.
pub fn start_print(
    mac: String,
    job: PrintJob,
    bitmap: Vec<u8>,
    options: openlabel_core::PrintOptions,
) {
    std::thread::spawn(move || {
        push(match connect_and_print(&mac, job, &bitmap, &options) {
            Ok(()) => OpEvent::Printed,
            Err(error) => OpEvent::PrintFailed(error.to_string()),
        });
    });
}

/// Rasterizes a composed label SVG on a background thread so the potentially slow render
/// never blocks the UI coordinator loop. `generation` tags the result so a stale render
/// can be discarded.
pub fn start_render_svg(
    generation: u64,
    svg: String,
    target: openlabel_core::Target,
    font_dir: Option<PathBuf>,
) {
    std::thread::spawn(move || {
        push(
            match openlabel_core::render_svg(&svg, target, font_dir.as_deref()) {
                Ok(label) => OpEvent::LabelRendered {
                    generation,
                    preview_png: label.preview_png,
                    bitmap: label.bitmap,
                },
                Err(error) => OpEvent::LabelFailed(format!("SVG error: {error}")),
            },
        );
    });
}

/// Adds the scanned device at `mac` as a printer on a background thread: pairs with it if
/// needed, then connects and confirms it speaks the printer protocol. Reports the same
/// [`OpEvent::Connected`] as any other connection, so a device only becomes a printer here by
/// answering.
pub fn start_add_printer(mac: String, model: PrinterModel) {
    std::thread::spawn(move || {
        push(match add_printer(&mac, model) {
            Ok(diagnostics) => OpEvent::Connected { mac, diagnostics },
            Err(error) => OpEvent::AddPrinterFailed(error.to_string()),
        });
    });
}

#[cfg(target_os = "android")]
mod imp {
    use std::time::Duration;

    use super::{DeviceInfo, Diagnostics, PathBuf, PrintJob, PrinterModel};
    use openlabel_core::{android, Error};

    pub fn cache_base() -> PathBuf {
        android::cache_dir()
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir())
    }

    pub fn list_devices() -> Vec<DeviceInfo> {
        android::list_bonded_devices().unwrap_or_default()
    }

    pub fn start_discovery() {
        android::start_discovery().ok();
    }

    pub fn discovered_devices() -> Vec<DeviceInfo> {
        android::discovered_devices().unwrap_or_default()
    }

    pub fn disconnect() {
        android::disconnect().ok();
    }

    pub fn request_pick_svg() {
        android::pick_svg().ok();
    }

    pub fn take_picked_svg_path() -> Option<String> {
        android::take_picked_svg_path()
    }

    /// Interval between bond-state checks while the OS pairing prompt is up.
    const BOND_POLL: Duration = Duration::from_millis(500);
    /// Bond-state checks before an add gives up — a minute, since bonding waits on a system
    /// prompt the user has to accept.
    const BOND_ATTEMPTS: u32 = 120;

    pub(super) fn add_printer(
        mac: &str,
        model: PrinterModel,
    ) -> openlabel_core::Result<Diagnostics> {
        match android::pair(mac)? {
            android::Bond::Bonded => {}
            android::Bond::Bonding => await_bond(mac)?,
            android::Bond::Failed => {
                return Err(Error::Transport("could not start pairing".to_owned()));
            }
        }
        connect_and_diagnostics(mac, model)
    }

    /// Blocks until `mac` reports as bonded, giving up once the polls are exhausted.
    fn await_bond(mac: &str) -> openlabel_core::Result<()> {
        for _ in 0..BOND_ATTEMPTS {
            if android::is_bonded(mac)? {
                return Ok(());
            }
            std::thread::sleep(BOND_POLL);
        }
        Err(Error::Transport("pairing was not completed".to_owned()))
    }

    /// Opens the RFCOMM socket and reads status and battery over it. The socket alone says
    /// nothing about what the device is — the exchange is what identifies a printer.
    pub(super) fn connect_and_diagnostics(
        mac: &str,
        model: PrinterModel,
    ) -> openlabel_core::Result<Diagnostics> {
        let status = openlabel_core::fetch_status(android::connect(mac)?, model)?;
        // A model without a battery has no command to ask; skipping the exchange is what
        // keeps a mains-powered printer from failing the connect handshake outright.
        let battery = if model.has_battery() {
            Some(openlabel_core::fetch_battery(
                android::connect(mac)?,
                model,
            )?)
        } else {
            None
        };
        Ok(super::diagnostics_from(model, &status, battery.as_ref()))
    }

    pub(super) fn connect_and_print(
        mac: &str,
        job: PrintJob,
        bitmap: &[u8],
        options: &openlabel_core::PrintOptions,
    ) -> openlabel_core::Result<()> {
        let transport = android::connect(mac)?;
        openlabel_core::print_label(transport, job, bitmap, options)?;
        Ok(())
    }
}

#[cfg(target_os = "android")]
fn diagnostics_from(
    model: PrinterModel,
    status: &openlabel_core::PrinterStatus,
    battery: Option<&openlabel_core::BatteryData>,
) -> Diagnostics {
    let has_stock_reading = model.reads_label_tag() && status.has_readable_label();
    Diagnostics {
        model,
        readiness: status.readiness.to_string(),
        health: status.readiness.into(),
        label: has_stock_reading.then_some((status.label_width_mm, status.label_length_mm)),
        paper: has_stock_reading.then(|| status.paper_type.to_string()),
        battery: battery.map(|battery| Battery {
            percent: battery.battery_level_percent,
            charging: battery.charging,
        }),
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::{Battery, DeviceInfo, Diagnostics, Mutex, PathBuf, PrintJob, PrinterModel};

    static PICK_PENDING: Mutex<bool> = Mutex::new(false);

    pub fn cache_base() -> PathBuf {
        std::env::temp_dir()
    }

    /// No bonded devices off-device; the host build is a preview loop only.
    pub fn list_devices() -> Vec<DeviceInfo> {
        Vec::new()
    }

    pub fn start_discovery() {}

    pub fn discovered_devices() -> Vec<DeviceInfo> {
        Vec::new()
    }

    pub fn disconnect() {}

    /// Off-device, "picking" resolves to the bundled sample fixture so the preview path
    /// can be exercised without SAF.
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

    pub(super) fn add_printer(
        _mac: &str,
        _model: PrinterModel,
    ) -> openlabel_core::Result<Diagnostics> {
        Err(openlabel_core::Error::Transport(
            "pairing requires a physical device".to_owned(),
        ))
    }

    /// Sample data so the device page renders fully in the host preview loop. This host stub
    /// mirrors the fallible Android signature but can't fail.
    #[allow(clippy::unnecessary_wraps)]
    pub(super) fn connect_and_diagnostics(
        _mac: &str,
        model: PrinterModel,
    ) -> openlabel_core::Result<Diagnostics> {
        Ok(Diagnostics {
            model,
            readiness: "Ready (preview)".to_owned(),
            health: openlabel_core::ReadinessStatus::Ready.into(),
            label: model.reads_label_tag().then_some((14, 40)),
            paper: model.reads_label_tag().then(|| "Gapped".to_owned()),
            battery: model.has_battery().then_some(Battery {
                percent: 76,
                charging: false,
            }),
        })
    }

    pub(super) fn connect_and_print(
        _mac: &str,
        _job: PrintJob,
        _bitmap: &[u8],
        _options: &openlabel_core::PrintOptions,
    ) -> openlabel_core::Result<()> {
        Err(openlabel_core::Error::Transport(
            "printing requires a physical device".to_owned(),
        ))
    }
}

pub use imp::{
    cache_base, disconnect, discovered_devices, list_devices, request_pick_svg, start_discovery,
    take_picked_svg_path,
};
use imp::{add_printer, connect_and_diagnostics, connect_and_print};
