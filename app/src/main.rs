//! OpenLabel — Dioxus UI.
//!
//! One screen: pick a printer, load an SVG, preview the rendered label, and print.
//! Bluetooth and the file picker are native bridges (see `platform` and
//! `openlabel_core::android`); this layer is the UI on top.

mod fonts;
mod platform;

use std::time::Duration;

use base64::Engine;
use dioxus::prelude::*;
use openlabel_core::DeviceInfo;

fn main() {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    dioxus::launch(App);
}

#[allow(non_snake_case)]
fn App() -> Element {
    let font_dir = use_signal(|| fonts::ensure_font_dir().ok());
    let mut devices = use_signal(Vec::<DeviceInfo>::new);
    let mut selected_mac = use_signal(|| Option::<String>::None);
    let mut preview = use_signal(|| Option::<String>::None);
    let mut bitmap = use_signal(|| Option::<Vec<u8>>::None);
    let mut status = use_signal(|| "Ready.".to_owned());
    let mut discovered = use_signal(Vec::<DeviceInfo>::new);
    let mut scanning = use_signal(|| false);
    let mut copies = use_signal(|| 1_u16);

    // Populate the device list once from the bonded devices.
    use_hook(|| devices.set(platform::list_devices()));

    // The SVG picker and Bluetooth ops resolve asynchronously off the UI thread; poll
    // for their results and render a freshly picked SVG to a preview.
    use_future(move || async move {
        loop {
            futures_timer::Delay::new(Duration::from_millis(400)).await;

            if let Some(message) = platform::take_op_status() {
                status.set(message);
            }

            // While a scan is running, keep the discovered list fresh.
            if *scanning.read() {
                discovered.set(platform::discovered_devices());
            }

            if let Some(path) = platform::take_picked_svg_path() {
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        let dir = font_dir.read().clone();
                        match openlabel_core::render_svg(&text, dir.as_deref()) {
                            Ok(label) => {
                                preview.set(Some(to_data_uri(&label.preview_png)));
                                bitmap.set(Some(label.bitmap));
                                status.set("Label loaded.".to_owned());
                            }
                            Err(error) => status.set(format!("SVG error: {error}")),
                        }
                    }
                    Err(error) => status.set(format!("Read error: {error}")),
                }
            }
        }
    });

    let can_print = selected_mac.read().is_some() && bitmap.read().is_some();

    rsx! {
      style { {STYLESHEET} }
      main { class: "screen",
        h1 { "OpenLabel" }
        p { class: "subtitle", "Label printing — no accounts, no ads" }

        section {
          label { class: "field-label", "Printer" }
          div { class: "row",
            select {
              class: "select",
              onchange: move |event| {
                let value = event.value();
                if value.is_empty() {
                  selected_mac.set(None);
                  platform::disconnect();
                  status.set("Disconnected.".to_owned());
                } else {
                  selected_mac.set(Some(value.clone()));
                  status.set("Connecting…".to_owned());
                  platform::start_connect(value);
                }
              },
              option { value: "", "Select a bonded device…" }
              for device in devices.read().iter() {
                option { value: "{device.mac}", "{device.name} ({device.mac})" }
              }
            }
            button {
              class: "btn ghost",
              onclick: move |_| devices.set(platform::list_devices()),
              "Refresh"
            }
          }
        }

        section {
          label { class: "field-label", "Pair a new printer" }
          button {
            class: "btn ghost",
            onclick: move |_| {
              platform::start_discovery();
              scanning.set(true);
              discovered.set(Vec::new());
              status.set("Scanning… tap a device to pair.".to_owned());
            },
            "Scan"
          }
          for device in discovered.read().iter() {
            button {
              class: "btn discovered",
              onclick: {
                let mac = device.mac.clone();
                let name = device.name.clone();
                move |_| {
                  status.set(format!("Pairing {name}…"));
                  platform::start_pair(mac.clone());
                }
              },
              "Pair: {device.name} ({device.mac})"
            }
          }
        }

        section {
          label { class: "field-label", "Label" }
          button {
            class: "btn",
            onclick: move |_| {
              platform::request_pick_svg();
              status.set("Opening file picker…".to_owned());
            },
            "Load .svg"
          }
          if let Some(uri) = preview.read().as_ref() {
            div { class: "preview", img { src: "{uri}", alt: "label preview" } }
          } else {
            div { class: "preview empty", "No label loaded" }
          }
        }

        section {
          label { class: "field-label", "Options" }
          div { class: "row",
            label { class: "opt",
              "Copies"
              input {
                r#type: "number",
                min: "1",
                value: "{copies}",
                oninput: move |event| {
                  if let Ok(value) = event.value().parse::<u16>() {
                    copies.set(value.max(1));
                  }
                },
              }
            }
          }
        }

        section { class: "actions",
          button {
            class: "btn primary",
            disabled: !can_print,
            onclick: move |_| {
              if let (Some(mac), Some(payload)) =
                (selected_mac.read().clone(), bitmap.read().clone())
              {
                let options = openlabel_core::PrintOptions {
                  density: 8,
                  copies: *copies.read(),
                  gap_mm: 5.0,
                  gap_offset_mm: 0.0,
                };
                status.set("Printing…".to_owned());
                platform::start_print(mac, payload, options);
              }
            },
            "Print"
          }
          button {
            class: "btn ghost",
            disabled: selected_mac.read().is_none(),
            onclick: move |_| {
              if let Some(mac) = selected_mac.read().clone() {
                status.set("Checking printer…".to_owned());
                platform::start_status_check(mac);
              }
            },
            "Check status"
          }
        }

        p { class: "status", "{status}" }
      }
    }
}

fn to_data_uri(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

const STYLESHEET: &str = r#"
* { box-sizing: border-box; }
body { margin: 0; }
.screen {
  font-family: -apple-system, Roboto, system-ui, sans-serif;
  max-width: 480px; margin: 0 auto; padding: 20px;
  display: flex; flex-direction: column; gap: 18px; color: #14181f;
}
h1 { margin: 0; font-size: 28px; }
.subtitle { margin: -12px 0 0; color: #6b7280; font-size: 14px; }
.field-label { display: block; font-size: 13px; font-weight: 600; color: #374151; margin-bottom: 6px; }
.row { display: flex; gap: 8px; }
.select { flex: 1; padding: 10px; font-size: 15px; border: 1px solid #d1d5db; border-radius: 8px; background: #fff; }
.btn { padding: 10px 16px; font-size: 15px; border-radius: 8px; border: 1px solid #d1d5db; background: #fff; cursor: pointer; }
.btn.primary { background: #111827; color: #fff; border-color: #111827; }
.btn.primary:disabled { background: #9ca3af; border-color: #9ca3af; }
.btn.ghost { background: #f3f4f6; }
.btn.discovered { display: block; width: 100%; margin-top: 6px; text-align: left; }
.btn:disabled { cursor: not-allowed; opacity: 0.7; }
.preview { margin-top: 10px; border: 1px solid #e5e7eb; border-radius: 8px; padding: 10px; background: #fafafa; display: flex; justify-content: center; }
.preview img { image-rendering: pixelated; width: 100%; max-width: 284px; }
.preview.empty { color: #9ca3af; font-size: 14px; padding: 28px; }
.opt { display: flex; flex-direction: column; gap: 4px; flex: 1; font-size: 13px; font-weight: 600; color: #374151; }
.opt input { padding: 8px; border: 1px solid #d1d5db; border-radius: 8px; font-size: 15px; font-weight: 400; }
.actions { display: flex; gap: 8px; }
.status { font-size: 14px; color: #374151; background: #f9fafb; border-radius: 8px; padding: 10px 12px; margin: 0; }
"#;
