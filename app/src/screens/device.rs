//! One printer's page: its identity, live vitals, and the connection actions.
//!
//! Reached by tapping a printer on the Printers tab. Vitals are shown only while this
//! printer is the connected one — a reading belongs to the device it came from, and showing
//! it against any other would misreport the hardware.

use dioxus::prelude::*;
use dioxus_icons::lucide::{BatteryCharging, Printer, RefreshCw, Unlink};
use openlabel_core::PrinterModel;

use crate::state::{AppState, Battery, ConnectionState, Diagnostics, Overlay};

/// Radius of the battery ring in its 96×96 viewBox, and the resulting circumference the
/// charge arc is drawn against.
const RING_RADIUS: f32 = 40.0;
const RING_LENGTH: f32 = 2.0 * std::f32::consts::PI * RING_RADIUS;

#[component]
pub fn DeviceDetailPage() -> Element {
    let state = use_context::<AppState>();
    let connection = state.connection.read().clone();
    let printing = *state.printing.read();

    let Some(mac) = state.device_detail.read().clone() else {
        return rsx! {};
    };
    let name = state
        .devices
        .read()
        .iter()
        .find(|device| device.mac == mac)
        .map_or_else(|| mac.clone(), |device| device.name.clone());

    // Before a connection the model is whatever the advertised name implies; once connected
    // it is what the printer answered as.
    let model = if connection.connected_mac() == Some(mac.as_str()) {
        *state.model.read()
    } else {
        PrinterModel::from_device_name(&name)
    };

    let is_connected = connection.connected_mac() == Some(mac.as_str());
    let is_connecting = matches!(&connection, ConnectionState::Connecting(pending) if *pending == mac);
    let diagnostics = is_connected
        .then(|| state.diagnostics.read().clone())
        .flatten();

    rsx! {
        div { class: "editor",
            header { class: "editor-topbar",
                button { class: "btn small ghost",
                    onclick: move |_| { let mut overlay = state.overlay; overlay.set(Overlay::None); },
                    "Back"
                }
                span { class: "editor-title", "Printer" }
            }
            section { class: "print-body stack",
                div { class: if is_connected { "device-hero live" } else { "device-hero" },
                    div { class: "device-hero-top",
                        span { class: "device-glyph", Printer { size: 26 } }
                        span { class: "device-status",
                            span { class: if is_connected { "dot ok" } else { "dot" } }
                            if is_connecting { "Connecting…" }
                            else if is_connected { "Connected" }
                            else { "Offline" }
                        }
                    }
                    div {
                        div { class: "device-hero-name", "{name}" }
                        div { class: "device-hero-model", "{model.label()}" }
                        div { class: "device-hero-mac", "{mac}" }
                    }
                }

                if let Some(data) = diagnostics {
                    Vitals { data }
                } else if is_connecting {
                    div { class: "device-empty",
                        span { class: "spinner" }
                        span { "Waking the printer…" }
                    }
                } else {
                    div { class: "device-empty",
                        span { class: "muted",
                            if model.has_battery() {
                                "Connect to read this printer's status, battery and label stock."
                            } else {
                                "Connect to read this printer's status."
                            }
                        }
                    }
                }

                div { class: "device-actions",
                    if is_connected {
                        button { class: "btn",
                            disabled: printing,
                            onclick: move |_| super::refresh_diagnostics(&state),
                            span { class: "btn-icon", RefreshCw { size: 16 } }
                            "Refresh"
                        }
                        button { class: "btn ghost",
                            disabled: printing,
                            onclick: move |_| super::disconnect(&state),
                            span { class: "btn-icon", Unlink { size: 16 } }
                            "Disconnect"
                        }
                    } else {
                        button { class: "btn primary block large",
                            disabled: is_connecting,
                            onclick: {
                                let mac = mac.clone();
                                move |_| super::connect(&state, mac.clone())
                            },
                            if is_connecting { "Connecting…" } else { "Connect" }
                        }
                    }
                }
            }
        }
    }
}

/// The connected printer's live readings: charge, readiness, and the label stock it detected.
#[component]
fn Vitals(data: Diagnostics) -> Element {
    rsx! {
        div { class: if data.battery.is_some() { "vitals" } else { "vitals no-battery" },
            if let Some(battery) = data.battery {
                BatteryRing { battery }
            }

            div { class: "vitals-side",
                div { class: data.health.tile_class(),
                    div { class: "state-name", "{data.readiness}" }
                    div { class: "state-caption", "{data.health.caption()}" }
                }
                if data.model.reads_label_tag() {
                    Stock { label: data.label, paper: data.paper }
                }
            }
        }
    }
}

/// The charge dial, shown only for printers that report one.
#[component]
fn BatteryRing(battery: Battery) -> Element {
    let percent = battery.percent.min(100);
    let arc = f32::from(percent) / 100.0 * RING_LENGTH;
    let dash = format!("{arc:.1} {RING_LENGTH:.1}");
    let stroke = battery_stroke(percent);

    rsx! {
        div { class: "ring",
            svg { view_box: "0 0 96 96", width: "96", height: "96",
                circle {
                    class: "ring-track", cx: "48", cy: "48", r: "{RING_RADIUS}",
                    fill: "none", stroke_width: "8",
                }
                // Rotated so the arc starts at twelve o'clock rather than three.
                circle {
                    class: "ring-value", cx: "48", cy: "48", r: "{RING_RADIUS}",
                    fill: "none", stroke_width: "8", stroke: "{stroke}",
                    stroke_linecap: "round", stroke_dasharray: "{dash}",
                    transform: "rotate(-90 48 48)",
                }
            }
            div { class: "ring-face",
                div { class: "ring-pct", "{percent}" span { class: "ring-unit", "%" } }
                div { class: "ring-cap",
                    if battery.charging {
                        span { class: "ring-bolt", BatteryCharging { size: 13 } }
                    }
                    if battery.charging { "charging" } else { "battery" }
                }
            }
        }
    }
}

/// The loaded label stock, drawn to the proportions the printer reported so the size reads at
/// a glance rather than as a pair of numbers.
#[component]
fn Stock(label: Option<(u8, u8)>, paper: Option<String>) -> Element {
    let paper = paper.unwrap_or_else(|| "Unknown paper type".to_owned());
    let Some((width, length)) = label else {
        return rsx! {
            div { class: "stock",
                div { class: "stock-swatch empty" }
                div { class: "stock-text",
                    div { class: "stock-size muted", "No tag detected" }
                    div { class: "stock-paper", "{paper}" }
                }
            }
        };
    };
    // Lay the label on its side (long edge across) and scale it into the swatch box.
    let (long, short) = (
        f32::from(width.max(length)).max(1.0),
        f32::from(width.min(length)).max(1.0),
    );
    let swatch_w = 62.0_f32;
    let swatch_h = (swatch_w * short / long).clamp(16.0, 44.0);

    rsx! {
        div { class: "stock",
            div { class: "stock-swatch",
                div {
                    class: "stock-die",
                    style: "width: {swatch_w}px; height: {swatch_h}px;",
                }
            }
            div { class: "stock-text",
                div { class: "stock-size", "{width} × {length} mm" }
                div { class: "stock-paper", "{paper}" }
            }
        }
    }
}

/// Ring colour by charge: healthy, getting low, or about to die.
fn battery_stroke(percent: u8) -> &'static str {
    match percent {
        0..=15 => "#f43f5e",
        16..=40 => "#f59e0b",
        _ => "#10b981",
    }
}
