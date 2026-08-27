//! The app's Dioxus user interface.
//!
//! A bottom-tab app over the `openlabel_core` bridge: a Design screen (compose text and
//! SVG elements into a label, save/load templates), a Print screen (preview, copies,
//! print), a Printers screen (connect, pair, status/battery), and Settings. Bluetooth and
//! the file picker are native bridges (see `platform` and `openlabel_core::android`); this
//! layer is the UI on top.

mod editor;
mod fonts;
mod logic;
mod medium;
mod platform;
mod printers;
mod screens;
mod state;
mod templates;

use std::time::Duration;

use base64::Engine;
use dioxus::document;
use dioxus::prelude::*;
use openlabel_core::{DeviceInfo, PrinterModel};

use logic::Effect;
use screens::{
    AddMediumPage, BottomNav, DeviceDetailPage, EditorPage, MediaPage, NewTemplatePage, PrintPage,
    PrintersScreen, SettingsScreen, TemplateDetailPage, TemplatesScreen, ToastView, STYLESHEET,
};
use state::{AppState, ConnectionState, Overlay, Screen, Toast};

fn main() {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    dioxus::launch(App);
}

#[allow(non_snake_case)]
fn App() -> Element {
    let state = use_app_state();
    use_context_provider(|| state);

    // Populate the device lists and saved templates once.
    use_hook(|| {
        let mut template_entries = state.templates;
        let mut media = state.media;
        printers::refresh(&state);
        template_entries.set(templates::entries(*state.model.peek()));
        media.set(medium::all());
    });

    // Background Bluetooth ops and the SVG picker resolve off the UI thread; poll their
    // results, render a freshly picked SVG, and age out the current toast.
    use_future(move || async move {
        loop {
            futures_timer::Delay::new(Duration::from_millis(300)).await;
            apply_events(&state);
            ingest_picked_svg(&state);
            recompose_if_dirty(&state);
            tick_scan(&state);
            age_toast(&state);
        }
    });

    // Opt the WebView into drawing under the system bars so `env(safe-area-inset-*)`
    // reports real insets; the layout then pads the top/bottom bars to clear them.
    let viewport = rsx! {
        document::Meta {
            name: "viewport",
            content: "width=device-width, initial-scale=1.0, viewport-fit=cover",
        }
    };

    // Media, Design, and Print are dedicated full-screen overlays over the tabbed app.
    let overlay = match *state.overlay.read() {
        Overlay::NewTemplate => Some(rsx! { NewTemplatePage {} }),
        Overlay::Media => Some(rsx! { MediaPage {} }),
        Overlay::AddMedium => Some(rsx! { AddMediumPage {} }),
        Overlay::TemplateDetail => Some(rsx! { TemplateDetailPage {} }),
        Overlay::DeviceDetail => Some(rsx! { DeviceDetailPage {} }),
        Overlay::Design => Some(rsx! { EditorPage {} }),
        Overlay::Print => Some(rsx! { PrintPage {} }),
        Overlay::None => None,
    };
    if let Some(page) = overlay {
        return rsx! {
            {viewport}
            style { {STYLESHEET} }
            {page}
            ToastView {}
        };
    }

    let screen = *state.screen.read();
    rsx! {
        {viewport}
        style { {STYLESHEET} }
        div { class: "app",
            header { class: "topbar",
                h1 { "{screen.label()}" }
                if matches!(screen, Screen::Templates) {
                    p { class: "subtitle", "Label printing — no accounts, no ads" }
                }
            }
            main { class: "content",
                match screen {
                    Screen::Templates => rsx! { TemplatesScreen {} },
                    Screen::Printers => rsx! { PrintersScreen {} },
                    Screen::Settings => rsx! { SettingsScreen {} },
                }
            }
            ToastView {}
            BottomNav {}
        }
    }
}

/// Builds the app's signal-backed state. A custom hook: it calls `use_signal` in a fixed
/// order, so it must run unconditionally from the component root.
fn use_app_state() -> AppState {
    AppState {
        screen: use_signal(|| Screen::Templates),
        overlay: use_signal(|| Overlay::None),
        print_return: use_signal(|| Overlay::None),
        font_dir: use_signal(|| fonts::ensure_font_dir().ok()),
        devices: use_signal(Vec::<DeviceInfo>::new),
        discovered: use_signal(Vec::<DeviceInfo>::new),
        scanning: use_signal(|| false),
        scan_ticks: use_signal(|| 0_u8),
        connection: use_signal(|| ConnectionState::Disconnected),
        model: use_signal(PrinterModel::default),
        diagnostics: use_signal(|| None),
        preview: use_signal(|| None),
        bitmap: use_signal(|| None),
        label_id: use_signal(|| None),
        label_name: use_signal(|| None),
        media: use_signal(Vec::<medium::Medium>::new),
        new_template_name: use_signal(String::new),
        new_medium: use_signal(|| None),
        label: use_signal(|| editor::Canvas::DEFAULT),
        canvas: use_signal(|| editor::Canvas::DEFAULT),
        gap: use_signal(|| 0.0_f32),
        shape: use_signal(|| editor::Shape::Rectangle),
        orientation: use_signal(|| editor::Orientation::Deg0),
        elements: use_signal(Vec::<editor::Element>::new),
        selected: use_signal(|| None),
        dirty: use_signal(|| false),
        render_gen: use_signal(|| 0_u64),
        templates: use_signal(Vec::<templates::TemplateEntry>::new),
        template_detail: use_signal(|| None),
        device_detail: use_signal(|| None),
        copies: use_signal(|| 1_u16),
        density: use_signal(|| 8_u8),
        printing: use_signal(|| false),
        toast: use_signal(|| None),
    }
}

/// Drains background-operation events, folding each into state via the pure
/// [`logic::reduce`] and applying the resulting effects to signals.
fn apply_events(state: &AppState) {
    for event in platform::drain_events() {
        let effects = {
            let connection = state.connection.peek();
            logic::reduce(&connection, event)
        };
        for effect in effects {
            apply_effect(state, effect);
        }
    }
}

fn apply_effect(state: &AppState, effect: Effect) {
    match effect {
        Effect::SetConnection(connection) => {
            let mut signal = state.connection;
            signal.set(connection);
        }
        Effect::SetModel(model) => {
            let mut signal = state.model;
            signal.set(model);
        }
        Effect::RememberPrinter(mac) => {
            if let Err(error) = printers::remember(&mac) {
                state.notify(Toast::error(format!("Could not save printer: {error}")));
            }
            printers::refresh(state);
        }
        Effect::SetDiagnostics(diagnostics) => {
            let mut signal = state.diagnostics;
            signal.set(diagnostics);
        }
        Effect::SetPrinting(printing) => {
            let mut signal = state.printing;
            signal.set(printing);
        }
        Effect::SetLabel {
            generation,
            preview_png: _,
            bitmap,
        } => {
            // Drop results from a render that a newer edit has already superseded. The
            // on-screen preview is the oriented SVG set in `recompose_if_dirty`; this render
            // supplies the print bitmap (the fixed print-head frame).
            if logic::accept_render(generation, *state.render_gen.peek()) {
                let mut label_bitmap = state.bitmap;
                label_bitmap.set(Some(bitmap));
            }
        }
        Effect::Notify(toast) => state.notify(toast),
    }
}

/// Adds a freshly picked SVG file to the design as a new element.
fn ingest_picked_svg(state: &AppState) {
    const MAX_SVG_BYTES: u64 = 2 * 1024 * 1024;
    let Some(path) = platform::take_picked_svg_path() else {
        return;
    };
    if std::fs::metadata(&path).map_or(0, |meta| meta.len()) > MAX_SVG_BYTES {
        state.notify(Toast::error("That SVG is too large (max 2 MB)."));
        return;
    }
    match std::fs::read_to_string(&path) {
        Ok(source) => {
            let name = file_name(&path);
            let mut elements = state.elements;
            let mut selected = state.selected;
            let mut dirty = state.dirty;
            let orientation = *state.orientation.peek();
            let canvas = orientation.display(*state.canvas.peek());
            elements
                .write()
                .push(editor::Element::svg(name, source, canvas, orientation));
            selected.set(Some(elements.peek().len() - 1));
            dirty.set(true);
            state.notify(Toast::success("Added SVG."));
        }
        Err(error) => state.notify(Toast::error(format!("Read error: {error}"))),
    }
}

/// When the design has changed, composes it to an SVG and renders it off-thread. An empty
/// design clears the preview and print payload.
fn recompose_if_dirty(state: &AppState) {
    if !*state.dirty.peek() {
        return;
    }
    let mut dirty = state.dirty;
    dirty.set(false);

    // Bump the render generation so any render still in flight is treated as stale.
    let mut render_gen = state.render_gen;
    let generation = *render_gen.peek() + 1;
    render_gen.set(generation);

    let elements = state.elements.peek();
    if elements.is_empty() {
        let mut preview = state.preview;
        let mut bitmap = state.bitmap;
        preview.set(None);
        bitmap.set(None);
        return;
    }
    let editable = *state.canvas.peek();
    let orientation = *state.orientation.peek();
    // On-screen preview: the design in the editor's orientation.
    let mut preview = state.preview;
    preview.set(Some(to_svg_data_uri(&editor::preview_svg(
        &elements,
        editable,
        orientation,
    ))));
    // Print raster: the fixed print-head frame, rendered off-thread.
    let svg = editor::compose_svg(&elements, editable);
    let font_dir = state.font_dir.peek().clone();
    // The raster must land on the same grid the print job will declare, so both derive it
    // from the connected model rather than each assuming a frame.
    let target = state.model.peek().target_for((editable.w, editable.h));
    platform::start_render_svg(generation, svg, target, font_dir);
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// While a scan is active, refreshes the discovered list and stops it when the fixed
/// discovery window elapses.
fn tick_scan(state: &AppState) {
    if !*state.scanning.peek() {
        return;
    }
    let mut discovered = state.discovered;
    discovered.set(platform::discovered_devices());
    let (remaining, finished) = logic::next_scan(*state.scan_ticks.peek());
    let mut scan_ticks = state.scan_ticks;
    scan_ticks.set(remaining);
    if finished {
        let mut scanning = state.scanning;
        scanning.set(false);
        let found = printers::addable(&state.discovered.peek(), &state.devices.peek()).len();
        state.notify(Toast::info(format!("Scan finished — {found} found.")));
    }
}

/// Counts the current toast down and clears it when it expires.
fn age_toast(state: &AppState) {
    let mut toast = state.toast;
    let current = toast.peek().clone();
    if let Some(mut current) = current {
        if current.ticks_left <= 1 {
            toast.set(None);
        } else {
            current.ticks_left -= 1;
            toast.set(Some(current));
        }
    }
}

fn to_svg_data_uri(svg: &str) -> String {
    format!(
        "data:image/svg+xml;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(svg)
    )
}
