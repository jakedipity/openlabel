//! Shared application state and the small value types the screens render.
//!
//! [`AppState`] is a `Copy` bundle of signals provided through Dioxus context so every
//! screen reads and drives the same state. Background Bluetooth work reports back through
//! [`crate::platform`] events, which the root poll loop folds into these signals.

use std::path::PathBuf;

use dioxus::prelude::*;
use dioxus_icons::lucide::{Bluetooth, LayoutTemplate, Settings};
use openlabel_core::{DeviceInfo, PrinterModel, ReadinessStatus};

use crate::editor::{Canvas, Element, Orientation, Shape};
use crate::medium::Medium;
use crate::templates::TemplateEntry;

/// The top-level destinations selected by the bottom tab bar. The label editor and the
/// print view are not tabs — they're dedicated full-screen overlays (see [`Overlay`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Templates,
    Printers,
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 3] = [Screen::Templates, Screen::Printers, Screen::Settings];

    pub fn label(self) -> &'static str {
        match self {
            Screen::Templates => "Templates",
            Screen::Printers => "Printers",
            Screen::Settings => "Settings",
        }
    }

    /// The Lucide icon rendered in the tab bar for this screen.
    pub fn icon(self) -> dioxus::prelude::Element {
        match self {
            Screen::Templates => rsx! { LayoutTemplate { size: 22 } },
            Screen::Printers => rsx! { Bluetooth { size: 22 } },
            Screen::Settings => rsx! { Settings { size: 22 } },
        }
    }
}

/// A full-screen view layered over the tabbed app. [`Overlay::None`] shows the tabs;
/// [`Overlay::NewTemplate`] names a new template and chooses its medium via [`Overlay::Media`]
/// (which adds new media via [`Overlay::AddMedium`]); [`Overlay::TemplateDetail`] is a saved
/// template's preview and metadata; [`Overlay::Design`] is the label editor and
/// [`Overlay::Print`] is the print view. Those are reachable from the Templates tab; Edit/Print
/// open from the detail view, and Print is also reachable from Design.
/// [`Overlay::DeviceDetail`] is one printer's page, opened from the Printers tab.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    NewTemplate,
    Media,
    AddMedium,
    TemplateDetail,
    DeviceDetail,
    Design,
    Print,
}

/// Connection lifecycle for the selected printer. Distinguishing `Connecting` from
/// `Connected` lets the UI disable printing until a link is actually established.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting(String),
    Connected(String),
}

impl ConnectionState {
    pub fn connected_mac(&self) -> Option<&str> {
        match self {
            ConnectionState::Connected(mac) => Some(mac),
            _ => None,
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self, ConnectionState::Connected(_))
    }
}

/// What a readiness reading means for the user: ready to print, waiting on the printer, or
/// needing them to fix something. Drives the colour of the readiness tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ready,
    Busy,
    NeedsAttention,
    /// The printer is reachable but reports no readiness — it implements no status query.
    /// Distinct from `NeedsAttention`: nothing is wrong, there is just nothing to show.
    Unreported,
}

impl From<ReadinessStatus> for Health {
    fn from(readiness: ReadinessStatus) -> Self {
        match readiness {
            ReadinessStatus::Ready => Health::Ready,
            ReadinessStatus::Busy => Health::Busy,
            ReadinessStatus::NotReported => Health::Unreported,
            ReadinessStatus::LidOpen
            | ReadinessStatus::PaperJam
            | ReadinessStatus::OutOfPaper
            | ReadinessStatus::Paused
            | ReadinessStatus::Error
            | ReadinessStatus::Unknown(_) => Health::NeedsAttention,
        }
    }
}

impl Health {
    /// Class list for the readiness tile in this state.
    pub fn tile_class(self) -> &'static str {
        match self {
            Health::Ready => "state-tile ready",
            Health::Busy => "state-tile busy",
            Health::NeedsAttention => "state-tile warn",
            Health::Unreported => "state-tile muted",
        }
    }

    /// A short caption naming what the reading means.
    pub fn caption(self) -> &'static str {
        match self {
            Health::Ready => "Ready to print",
            Health::Busy => "Working",
            Health::NeedsAttention => "Needs attention",
            Health::Unreported => "This printer reports no status",
        }
    }
}

/// A battery reading, for printers that have one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// A snapshot of the printer's reported status, for the device page. Which fields carry a
/// reading depends on the model: a mains-powered printer has no `battery`, and one without an
/// RFID reader reports no `label` or `paper`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostics {
    pub model: PrinterModel,
    pub readiness: String,
    pub health: Health,
    /// Detected label size in millimetres (`width`, `length`), if the printer read a tag.
    pub label: Option<(u8, u8)>,
    /// The paper type, known only when the printer read a tag — the status frame reports it
    /// as zero (which decodes as `Continuous`) when it has nothing to report.
    pub paper: Option<String>,
    pub battery: Option<Battery>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

impl ToastKind {
    pub fn class(self) -> &'static str {
        match self {
            ToastKind::Info => "toast info",
            ToastKind::Success => "toast success",
            ToastKind::Error => "toast error",
        }
    }
}

/// A transient message shown at the bottom of the screen. `ticks_left` counts down on the
/// root poll loop so the toast auto-dismisses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub ticks_left: u8,
}

impl Toast {
    const LIFETIME_TICKS: u8 = 10;

    pub fn info(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Info)
    }

    pub fn success(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Success)
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Error)
    }

    fn new(message: impl Into<String>, kind: ToastKind) -> Self {
        Self {
            message: message.into(),
            kind,
            ticks_left: Self::LIFETIME_TICKS,
        }
    }
}

/// A `Copy` handle to every piece of app state, shared via Dioxus context.
#[derive(Clone, Copy)]
pub struct AppState {
    pub screen: Signal<Screen>,
    /// The full-screen overlay currently shown over the tabbed app, if any.
    pub overlay: Signal<Overlay>,
    /// Where the Print view's Back button returns to (the view it was opened from).
    pub print_return: Signal<Overlay>,
    pub font_dir: Signal<Option<PathBuf>>,
    /// Bonded devices confirmed to be printers (see [`crate::printers`]).
    pub devices: Signal<Vec<DeviceInfo>>,
    pub discovered: Signal<Vec<DeviceInfo>>,
    pub scanning: Signal<bool>,
    /// Poll ticks remaining before an active scan auto-stops (Bluetooth Classic discovery
    /// runs for a fixed window, with no completion callback on the Rust side).
    pub scan_ticks: Signal<u8>,
    pub connection: Signal<ConnectionState>,
    /// The model of the printer currently in play — the connected one, or the last one
    /// selected. Every geometry decision (imageable area, render grid, print job) reads it.
    pub model: Signal<PrinterModel>,
    pub diagnostics: Signal<Option<Diagnostics>>,
    pub preview: Signal<Option<String>>,
    pub bitmap: Signal<Option<Vec<u8>>>,
    /// The id of the template being edited, if it has been saved (`None` for a new, unsaved
    /// design). The design's editable display name is [`Self::label_name`].
    pub label_id: Signal<Option<String>>,
    pub label_name: Signal<Option<String>>,
    /// Saved print media, shown for selection when starting a new template.
    pub media: Signal<Vec<Medium>>,
    /// The name entered on the New-template page (persists while choosing a medium).
    pub new_template_name: Signal<String>,
    /// The medium chosen for the new template, if one has been picked yet.
    pub new_medium: Signal<Option<Medium>>,
    /// The full physical label size in millimetres, for the die-cut frame.
    pub label: Signal<Canvas>,
    /// The editable (printable) canvas in millimetres — elements are authored against this.
    pub canvas: Signal<Canvas>,
    /// The label gap in millimetres, carried from the medium into the saved template.
    pub gap: Signal<f32>,
    pub shape: Signal<Shape>,
    /// How the editor view is rotated (the design data stays in the print frame).
    pub orientation: Signal<Orientation>,
    /// The label design being composed, in paint order.
    pub elements: Signal<Vec<Element>>,
    /// Index of the selected element in `elements`, if any.
    pub selected: Signal<Option<usize>>,
    /// Set when the design changed and the composed preview needs re-rendering.
    pub dirty: Signal<bool>,
    /// Monotonic id of the latest requested render; results from older ids are discarded so
    /// a slow earlier render can't overwrite a newer one.
    pub render_gen: Signal<u64>,
    /// Saved templates, each with a rendered thumbnail, for the Templates tab.
    pub templates: Signal<Vec<TemplateEntry>>,
    /// The saved template shown in the detail overlay, by name.
    pub template_detail: Signal<Option<String>>,
    /// The printer shown in the device overlay, by address.
    pub device_detail: Signal<Option<String>>,
    pub copies: Signal<u16>,
    pub density: Signal<u8>,
    pub printing: Signal<bool>,
    pub toast: Signal<Option<Toast>>,
}

impl AppState {
    /// Shows a toast, replacing any current one.
    pub fn notify(mut self, toast: Toast) {
        self.toast.set(Some(toast));
    }
}
