//! The tabbed screens (Templates, Printers, Settings), the medium picker and print views,
//! the bottom tab bar, the toast, and the cross-screen navigation handlers. The full-screen
//! label editor lives in [`design`] and the stylesheet in [`style`]. Each screen reads and
//! drives the shared [`AppState`] from context.

mod design;
mod device;
mod style;

use dioxus::prelude::*;
use dioxus_icons::lucide::{ChevronRight, Minus, Plus};
use openlabel_core::{PrintJob, PrintOptions, PrinterModel};

use crate::editor;
use crate::medium::{self, Medium};
use crate::state::{AppState, ConnectionState, Overlay, Screen, Toast};
use crate::{platform, printers, templates};

pub use design::EditorPage;
pub use device::DeviceDetailPage;
pub use style::STYLESHEET;

/// Persistent bottom tab bar switching the active [`Screen`].
#[component]
pub fn BottomNav() -> Element {
    let mut screen = use_context::<AppState>().screen;
    let active = *screen.read();
    rsx! {
        nav { class: "tabbar",
            for tab in Screen::ALL {
                button {
                    class: if tab == active { "tab active" } else { "tab" },
                    onclick: move |_| screen.set(tab),
                    span { class: "tab-icon", {tab.icon()} }
                    span { class: "tab-label", "{tab.label()}" }
                }
            }
        }
    }
}

/// Auto-dismissing status message anchored above the tab bar.
#[component]
pub fn ToastView() -> Element {
    let toast = use_context::<AppState>().toast;
    let current = toast.read().clone();
    rsx! {
        if let Some(toast) = current {
            div { class: "{toast.kind.class()}", "{toast.message}" }
        }
    }
}

/// The New-template page: name the template and pick its medium (on a separate page), then
/// create the design.
#[component]
pub fn NewTemplatePage() -> Element {
    let state = use_context::<AppState>();
    let mut new_template_name = state.new_template_name;
    let selected = state.new_medium.read().clone();

    rsx! {
        div { class: "editor",
            header { class: "editor-topbar",
                button { class: "btn small ghost",
                    onclick: move |_| { let mut overlay = state.overlay; overlay.set(Overlay::None); },
                    "Back"
                }
                span { class: "editor-title", "New template" }
            }
            section { class: "print-body stack",
                div { class: "card",
                    div { class: "card-head", h2 { "Template name" } }
                    input {
                        class: "text-input",
                        placeholder: "Untitled",
                        value: "{new_template_name}",
                        oninput: move |event| new_template_name.set(event.value()),
                    }
                }
                div { class: "card",
                    div { class: "card-head", h2 { "Medium" } }
                    button { class: "list-item",
                        onclick: move |_| { let mut overlay = state.overlay; overlay.set(Overlay::Media); },
                        if let Some(medium) = &selected {
                            div {
                                div { class: "strong", "{medium.name}" }
                                div { class: "muted small",
                                    "{medium.width_mm}×{medium.height_mm} mm · gap {medium.gap_mm} · {medium.shape.label()}"
                                }
                            }
                            span { class: "pill ghost", "Change" }
                        } else {
                            span { class: "muted", "Choose a medium" }
                            span { class: "pill ghost", "Select" }
                        }
                    }
                }
                button { class: "btn primary block large",
                    disabled: selected.is_none(),
                    onclick: move |_| create_new_template(&state),
                    "Create"
                }
            }
        }
    }
}

/// The print-medium picker: choose a saved medium for the new template, or add a new one.
#[component]
pub fn MediaPage() -> Element {
    let state = use_context::<AppState>();
    let mut author = use_signal(|| medium::Author::Mine);
    // Stub filter: toggles visually but doesn't affect results yet.
    let mut compatible_only = use_signal(|| false);

    let selected_author = *author.read();
    let media: Vec<Medium> = match selected_author {
        medium::Author::Mine => state.media.read().clone(),
        medium::Author::System => medium::system_media(),
    };

    rsx! {
        div { class: "editor",
            header { class: "editor-topbar",
                button { class: "btn small ghost",
                    onclick: move |_| { let mut overlay = state.overlay; overlay.set(Overlay::NewTemplate); },
                    "Back"
                }
                span { class: "editor-title", "Choose a medium" }
            }
            div { class: "media-split",
                aside { class: "media-filters",
                    div { class: "filter-group",
                        div { class: "filter-label", "Author" }
                        for option in medium::Author::ALL {
                            button {
                                class: if selected_author == option { "btn small primary block" } else { "btn small block" },
                                onclick: move |_| author.set(option),
                                "{option.label()}"
                            }
                        }
                    }
                    div { class: "filter-group",
                        div { class: "filter-label", "Compatibility" }
                        button {
                            class: if *compatible_only.read() { "btn small primary block" } else { "btn small block" },
                            onclick: move |_| { let on = *compatible_only.peek(); compatible_only.set(!on); },
                            "Compatible only"
                        }
                    }
                }
                section { class: "media-previews",
                    div { class: "medium-list",
                        button { class: "add-medium-row",
                            onclick: move |_| { let mut overlay = state.overlay; overlay.set(Overlay::AddMedium); },
                            span { class: "add-medium-icon", Plus { size: 18 } }
                            span { class: "strong", "Add medium" }
                        }
                        for entry in media {
                            div {
                                key: "{entry.id}",
                                class: "medium-row",
                                onclick: {
                                    let entry = entry.clone();
                                    move |_| select_medium(&state, entry.clone())
                                },
                                div { class: "medium-row-swatch",
                                    img { src: "{entry.preview_data_uri()}", alt: "{entry.name}" }
                                }
                                div { class: "medium-row-info",
                                    div { class: "strong", "{entry.name}" }
                                    div { class: "muted small",
                                        "{entry.width_mm}×{entry.height_mm} mm · gap {entry.gap_mm} · {entry.shape.label()}"
                                    }
                                }
                                if entry.author == medium::Author::Mine {
                                    button {
                                        class: "medium-delete-row",
                                        onclick: {
                                            let id = entry.id.clone();
                                            move |event: Event<MouseData>| {
                                                event.stop_propagation();
                                                delete_medium(&state, &id);
                                            }
                                        },
                                        "×"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The Add-medium page: a form to define and save a new user medium, reached from the medium
/// picker.
#[component]
pub fn AddMediumPage() -> Element {
    let state = use_context::<AppState>();
    let mut name = use_signal(String::new);
    let mut width = use_signal(|| "40".to_owned());
    let mut height = use_signal(|| "30".to_owned());
    let mut gap = use_signal(|| "3".to_owned());
    let mut shape = use_signal(|| editor::Shape::Rectangle);

    rsx! {
        div { class: "editor",
            header { class: "editor-topbar",
                button { class: "btn small ghost",
                    onclick: move |_| { let mut overlay = state.overlay; overlay.set(Overlay::Media); },
                    "Back"
                }
                span { class: "editor-title", "Add medium" }
            }
            section { class: "print-body stack",
                div { class: "card",
                    input {
                        class: "text-input",
                        placeholder: "Name",
                        value: "{name}",
                        oninput: move |event| name.set(event.value()),
                    }
                    div { class: "row",
                        input {
                            class: "text-input", r#type: "number", placeholder: "Width mm",
                            value: "{width}", oninput: move |event| width.set(event.value()),
                        }
                        input {
                            class: "text-input", r#type: "number", placeholder: "Height mm",
                            value: "{height}", oninput: move |event| height.set(event.value()),
                        }
                        input {
                            class: "text-input", r#type: "number", placeholder: "Gap mm",
                            value: "{gap}", oninput: move |event| gap.set(event.value()),
                        }
                    }
                    div { class: "seg",
                        for option in editor::Shape::ALL {
                            button {
                                class: if *shape.read() == option { "btn small primary" } else { "btn small" },
                                onclick: move |_| shape.set(option),
                                "{option.label()}"
                            }
                        }
                    }
                }
                button { class: "btn primary block large",
                    onclick: move |_| {
                        if add_medium(&state, &name.read(), &width.read(), &height.read(), &gap.read(), *shape.read()) {
                            let mut overlay = state.overlay;
                            overlay.set(Overlay::Media);
                        }
                    },
                    "Save medium"
                }
            }
        }
    }
}

/// The Templates tab: create a new template, or open a saved one's detail view.
#[component]
pub fn TemplatesScreen() -> Element {
    let state = use_context::<AppState>();
    rsx! {
        section { class: "stack",
            button { class: "btn primary block large",
                onclick: move |_| new_template(&state),
                "New template"
            }
            if state.templates.read().is_empty() {
                div { class: "card",
                    p { class: "muted", "No templates yet. Create one to design and print a label." }
                }
            } else {
                div { class: "template-grid",
                    for entry in state.templates.read().iter().cloned() {
                        button {
                            key: "{entry.id}",
                            class: "template-card",
                            onclick: {
                                let id = entry.id.clone();
                                move |_| open_template_detail(&state, &id)
                            },
                            div { class: "template-thumb",
                                img { src: "{entry.thumbnail}", alt: "{entry.name}" }
                            }
                            div { class: "template-name strong", "{entry.name}" }
                        }
                    }
                }
            }
        }
    }
}

/// A saved template's detail overlay: a large preview, its metadata, and the Edit, Print,
/// and Delete actions.
#[component]
pub fn TemplateDetailPage() -> Element {
    let state = use_context::<AppState>();
    // Load metadata off the file whenever the shown template changes; hooks run before any
    // early return so their order stays stable across renders.
    let info = use_memo(move || {
        let id = state.template_detail.read().clone()?;
        templates::info(&id).ok()
    });
    // Reveals the absolute created date while a relative label is tapped; resets when the
    // detail view is reopened.
    let mut show_absolute = use_signal(|| false);
    // The editable name, seeded from the shown template; committed on blur.
    let mut name_input = use_signal(|| {
        let id = state.template_detail.peek().clone().unwrap_or_default();
        state
            .templates
            .peek()
            .iter()
            .find(|entry| entry.id == id)
            .map_or_else(String::new, |entry| entry.name.clone())
    });
    let Some(id) = state.template_detail.read().clone() else {
        return rsx! {};
    };
    let thumbnail = state
        .templates
        .read()
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.thumbnail.clone());

    rsx! {
        div { class: "editor",
            header { class: "editor-topbar",
                button { class: "btn small ghost",
                    onclick: move |_| { let mut overlay = state.overlay; overlay.set(Overlay::None); },
                    "Back"
                }
                input {
                    class: "editor-name",
                    placeholder: "Template name",
                    value: "{name_input}",
                    oninput: move |event| name_input.set(event.value()),
                    onchange: {
                        let id = id.clone();
                        move |_| {
                            let typed = name_input.peek();
                            rename_template(&state, &id, typed.as_str());
                        }
                    },
                }
            }
            section { class: "print-body stack",
                div { class: "card",
                    div { class: "card-head", h2 { "Preview" } }
                    if let Some(uri) = thumbnail {
                        div { class: "preview", img { src: "{uri}", alt: "{name_input}" } }
                    } else {
                        div { class: "preview empty", "No preview" }
                    }
                }

                if let Some(info) = info.read().clone() {
                    div { class: "card",
                        div { class: "card-head", h2 { "Details" } }
                        div { class: "row between",
                            span { class: "muted small", "Size" }
                            span { "{info.width_mm}×{info.height_mm} mm" }
                        }
                        div { class: "row between",
                            span { class: "muted small", "Gap" }
                            span { "{info.gap_mm} mm" }
                        }
                        div { class: "row between",
                            span { class: "muted small", "Shape" }
                            span { "{info.shape.label()}" }
                        }
                        div { class: "row between",
                            span { class: "muted small", "Created" }
                            match templates::created_label(info.created) {
                                templates::Created::Recent { relative, absolute } => rsx! {
                                    button { class: "linklike",
                                        onclick: move |_| { let shown = *show_absolute.peek(); show_absolute.set(!shown); },
                                        if *show_absolute.read() { "{absolute}" } else { "{relative}" }
                                    }
                                },
                                templates::Created::Absolute(text) => rsx! { span { "{text}" } },
                            }
                        }
                    }
                }

                div { class: "row",
                    button { class: "btn block",
                        onclick: {
                            let id = id.clone();
                            move |_| edit_template(&state, &id)
                        },
                        "Edit"
                    }
                    button { class: "btn primary block",
                        onclick: {
                            let id = id.clone();
                            move |_| print_template(&state, &id)
                        },
                        "Print"
                    }
                }
                button { class: "btn ghost block",
                    onclick: {
                        let id = id.clone();
                        move |_| delete_template_from_detail(&state, &id)
                    },
                    "Delete"
                }
            }
        }
    }
}

/// The Print view: a full-screen overlay showing the connection, the rendered label, a
/// copies stepper, and the print action. Reached from a template card or from Design mode.
#[component]
pub fn PrintPage() -> Element {
    let state = use_context::<AppState>();
    let mut copies = state.copies;

    let connection = state.connection.read().clone();
    let has_label = state.preview.read().is_some();
    let can_print = connection.is_connected() && has_label && !*state.printing.read();
    let printing = *state.printing.read();
    let title = state.label_name.read().clone().unwrap_or_else(|| "Print".to_owned());

    rsx! {
        div { class: "editor",
            header { class: "editor-topbar",
                button { class: "btn small ghost", onclick: move |_| exit_print(&state), "Back" }
                span { class: "editor-title", "{title}" }
            }
            section { class: "print-body stack",
                match &connection {
                    ConnectionState::Connected(mac) => rsx! {
                        div { class: "banner ok",
                            span { class: "dot ok" }
                            span { "Connected to {device_name(&state, mac)}" }
                        }
                    },
                    ConnectionState::Connecting(_) => rsx! {
                        div { class: "banner",
                            span { class: "spinner" }
                            span { "Connecting…" }
                        }
                    },
                    ConnectionState::Disconnected => rsx! {
                        button { class: "banner tappable",
                            onclick: move |_| go_to_printers(&state),
                            span { class: "dot" }
                            span { "No printer connected — tap to choose one" }
                        }
                    },
                }

                div { class: "card",
                    div { class: "card-head", h2 { "Label" } }
                    if let Some(uri) = state.preview.read().as_ref() {
                        div { class: "preview", img { src: "{uri}", alt: "label preview" } }
                    } else {
                        div { class: "preview empty", "Rendering…" }
                    }
                }

                div { class: "card",
                    div { class: "card-head", h2 { "Copies" } }
                    div { class: "stepper",
                        button { class: "step",
                            disabled: *copies.read() <= 1,
                            onclick: move |_| { let n = *copies.read(); copies.set(n.saturating_sub(1).max(1)); },
                            Minus { size: 20 }
                        }
                        span { class: "step-value", "{copies}" }
                        button { class: "step",
                            onclick: move |_| { let n = *copies.read(); copies.set(n.saturating_add(1)); },
                            Plus { size: 20 }
                        }
                    }
                }

                button { class: "btn primary block large",
                    disabled: !can_print,
                    onclick: move |_| start_print(&state),
                    if printing { "Printing…" } else { "Print" }
                }
            }
        }
    }
}

#[component]
pub fn PrintersScreen() -> Element {
    let state = use_context::<AppState>();
    let connection = state.connection.read().clone();
    let connecting = matches!(connection, ConnectionState::Connecting(_));
    let scanning = *state.scanning.read();
    let unadded = printers::addable(&state.discovered.read(), &state.devices.read());

    rsx! {
        section { class: "stack",
            div { class: "card",
                div { class: "card-head",
                    h2 { "Printers" }
                    button { class: "btn ghost small",
                        onclick: move |_| printers::refresh(&state),
                        "Refresh"
                    }
                }
                if state.devices.read().is_empty() {
                    p { class: "muted", "No printers yet. Scan below to add one." }
                } else {
                    for device in state.devices.read().iter().cloned() {
                        {
                            let is_connected = connection.connected_mac() == Some(device.mac.as_str());
                            let model = PrinterModel::from_device_name(&device.name);
                            rsx! {
                                button {
                                    key: "{device.mac}",
                                    class: if is_connected { "list-item selected" } else { "list-item" },
                                    onclick: move |_| open_device_detail(&state, &device.mac),
                                    div {
                                        div { class: "strong", "{device.name}" }
                                        div { class: "muted small", "{model.label()} · {device.mac}" }
                                    }
                                    div { class: "row",
                                        if is_connected {
                                            span { class: "pill", "Connected" }
                                        }
                                        span { class: "row-chevron", ChevronRight { size: 18 } }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "card",
                div { class: "card-head",
                    h2 { "Add a printer" }
                    if scanning {
                        span { class: "spinner" }
                    }
                }
                p { class: "muted small",
                    "Tap a device to add it. It joins the list above only once it answers as a printer."
                }
                button { class: "btn block",
                    onclick: move |_| start_scan(&state),
                    if scanning { "Scanning…" } else { "Scan for printers" }
                }
                for device in unadded {
                    button {
                        key: "{device.mac}",
                        class: "list-item",
                        disabled: connecting,
                        onclick: move |_| add_printer(&state, device.clone()),
                        div {
                            div { class: "strong", "{device.name}" }
                            div { class: "muted small", "{device.mac}" }
                        }
                        span { class: "pill ghost", "Add" }
                    }
                }
            }
        }
    }
}

#[component]
pub fn SettingsScreen() -> Element {
    let state = use_context::<AppState>();
    let mut density = state.density;

    rsx! {
        section { class: "stack",
            div { class: "card",
                div { class: "card-head", h2 { "Print density" } }
                p { class: "muted small", "Higher values print darker. Lower values save the ribbon and reduce smudging." }
                div { class: "row between",
                    input {
                        r#type: "range",
                        min: "1",
                        max: "15",
                        value: "{density}",
                        class: "slider",
                        oninput: move |event| {
                            if let Ok(value) = event.value().parse::<u8>() {
                                density.set(value.clamp(1, 15));
                            }
                        },
                    }
                    span { class: "step-value", "{density}" }
                }
            }

            div { class: "card",
                div { class: "card-head", h2 { "About" } }
                div { class: "row between",
                    span { class: "muted small", "Version" }
                    span { "{env!(\"CARGO_PKG_VERSION\")}" }
                }
                div { class: "row between",
                    span { class: "muted small", "License" }
                    span { "AGPL-3.0-or-later" }
                }
                p { class: "muted small", "Local and private — no accounts, no ads, no cloud." }
            }
        }
    }
}

fn device_name(state: &AppState, mac: &str) -> String {
    state
        .devices
        .read()
        .iter()
        .find(|device| device.mac == mac)
        .map_or_else(|| mac.to_owned(), |device| device.name.clone())
}

/// Opens the device page for the printer at `mac`.
fn open_device_detail(state: &AppState, mac: &str) {
    let mut device_detail = state.device_detail;
    let mut overlay = state.overlay;
    device_detail.set(Some(mac.to_owned()));
    overlay.set(Overlay::DeviceDetail);
}

fn connect(state: &AppState, mac: String) {
    let mut connection = state.connection;
    let mut diagnostics = state.diagnostics;
    let model = model_of(state, &mac);
    connection.set(ConnectionState::Connecting(mac.clone()));
    diagnostics.set(None);
    state.notify(Toast::info("Connecting…"));
    platform::start_connect(mac, model);
}

/// The model of the added printer at `mac`, from the name it advertises. Falls back to the
/// default model when the address isn't in the added list — the connect exchange then
/// confirms what it actually is.
fn model_of(state: &AppState, mac: &str) -> PrinterModel {
    state
        .devices
        .peek()
        .iter()
        .find(|device| device.mac == mac)
        .map_or_else(PrinterModel::default, |device| {
            PrinterModel::from_device_name(&device.name)
        })
}

fn disconnect(state: &AppState) {
    let mut connection = state.connection;
    let mut diagnostics = state.diagnostics;
    platform::disconnect();
    connection.set(ConnectionState::Disconnected);
    diagnostics.set(None);
    state.notify(Toast::info("Disconnected."));
}

fn refresh_diagnostics(state: &AppState) {
    if let Some(mac) = state.connection.read().connected_mac().map(str::to_owned) {
        state.notify(Toast::info("Refreshing status…"));
        let model = *state.model.peek();
        platform::start_diagnostics(mac, model);
    }
}

/// Bluetooth Classic discovery runs ~12s; at a 300ms poll this many ticks bounds the scan.
const SCAN_TICKS: u8 = 44;

fn start_scan(state: &AppState) {
    let mut scanning = state.scanning;
    let mut scan_ticks = state.scan_ticks;
    let mut discovered = state.discovered;
    platform::start_discovery();
    scanning.set(true);
    scan_ticks.set(SCAN_TICKS);
    discovered.set(Vec::new());
    state.notify(Toast::info("Scanning… tap a device to add it."));
}

/// Pairs with a scanned device if needed and connects to confirm it is a printer. The
/// connection state follows along so the screen shows the attempt in progress.
fn add_printer(state: &AppState, device: openlabel_core::DeviceInfo) {
    let mut connection = state.connection;
    let mut diagnostics = state.diagnostics;
    let model = PrinterModel::from_device_name(&device.name);
    connection.set(ConnectionState::Connecting(device.mac.clone()));
    diagnostics.set(None);
    state.notify(Toast::info(format!("Adding {}…", device.name)));
    platform::start_add_printer(device.mac, model);
}

/// Starts a new template by opening the New-template page with an empty name and no medium.
fn new_template(state: &AppState) {
    let mut new_template_name = state.new_template_name;
    let mut new_medium = state.new_medium;
    let mut overlay = state.overlay;
    new_template_name.set(String::new());
    new_medium.set(None);
    overlay.set(Overlay::NewTemplate);
}

/// Selects `medium` for the new template and returns to the New-template page.
fn select_medium(state: &AppState, medium: Medium) {
    let mut new_medium = state.new_medium;
    let mut overlay = state.overlay;
    new_medium.set(Some(medium));
    overlay.set(Overlay::NewTemplate);
}

/// Begins the design for the new template using its chosen medium and entered name.
fn create_new_template(state: &AppState) {
    let Some(medium) = state.new_medium.peek().clone() else {
        return;
    };
    let name = state.new_template_name.peek().clone();
    start_design(state, &medium, &name);
}

/// Opens the detail overlay for the saved template `id`.
fn open_template_detail(state: &AppState, id: &str) {
    let mut detail = state.template_detail;
    let mut overlay = state.overlay;
    detail.set(Some(id.to_owned()));
    overlay.set(Overlay::TemplateDetail);
}

/// Begins a fresh design on `medium` under `name` (falling back to a unique "Untitled" when
/// blank) and opens Design mode.
fn start_design(state: &AppState, medium: &Medium, name: &str) {
    let orientation = editor::Orientation::longest_edge_at_bottom(medium.canvas());
    set_geometry(state, medium.canvas(), medium.gap_mm, medium.shape, orientation);
    let name = name.trim();
    let name = if name.is_empty() {
        unique_untitled(state)
    } else {
        name.to_owned()
    };
    let mut elements = state.elements;
    let mut selected = state.selected;
    let mut label_id = state.label_id;
    let mut label_name = state.label_name;
    let mut dirty = state.dirty;
    let mut overlay = state.overlay;
    elements.set(Vec::new());
    selected.set(None);
    label_id.set(Some(templates::new_id()));
    label_name.set(Some(name));
    dirty.set(true);
    overlay.set(Overlay::Design);
}

/// A default name for a new template that avoids colliding with existing template names
/// (`"Untitled"`, then `"Untitled-2"`, …), falling back to `"Untitled"` after 50 tries.
fn unique_untitled(state: &AppState) -> String {
    let taken: Vec<String> = state
        .templates
        .peek()
        .iter()
        .map(|entry| entry.name.clone())
        .collect();
    let is_free = |name: &str| !taken.iter().any(|existing| existing == name);
    if is_free("Untitled") {
        return "Untitled".to_owned();
    }
    (2..52)
        .map(|n| format!("Untitled-{n}"))
        .find(|candidate| is_free(candidate))
        .unwrap_or_else(|| "Untitled".to_owned())
}

/// Sets the design geometry: the full label, the editable canvas (imageable clamped to the
/// label), the gap, the shape, and the view orientation.
fn set_geometry(
    state: &AppState,
    label: editor::Canvas,
    gap_mm: f32,
    shape: editor::Shape,
    orientation: editor::Orientation,
) {
    let mut label_signal = state.label;
    let mut canvas = state.canvas;
    let mut gap = state.gap;
    let mut shape_signal = state.shape;
    let mut orientation_signal = state.orientation;
    label_signal.set(label);
    canvas.set(editor::editable(
        label,
        medium::imageable(*state.model.peek()),
    ));
    gap.set(gap_mm);
    shape_signal.set(shape);
    orientation_signal.set(orientation);
}

/// Loads the saved template `id` into the working design and opens Design mode.
fn edit_template(state: &AppState, id: &str) {
    if load_into_design(state, id) {
        let mut overlay = state.overlay;
        overlay.set(Overlay::Design);
    }
}

/// Loads the saved template `id` into the working design and jumps straight to Print mode,
/// returning to the template's detail view on Back.
fn print_template(state: &AppState, id: &str) {
    if load_into_design(state, id) {
        enter_print(state, Overlay::TemplateDetail);
    }
}

/// Loads template `id`'s name, geometry, and elements into the working-design signals. Returns
/// whether it loaded; a failed load toasts and leaves the design untouched.
fn load_into_design(state: &AppState, id: &str) -> bool {
    match templates::load(id) {
        Ok(template) => {
            set_geometry(state, template.canvas, template.gap_mm, template.shape, template.orientation);
            let mut list_elements = state.elements;
            let mut selected = state.selected;
            let mut label_id = state.label_id;
            let mut label_name = state.label_name;
            let mut dirty = state.dirty;
            list_elements.set(template.elements);
            selected.set(None);
            label_id.set(Some(id.to_owned()));
            label_name.set(Some(template.name));
            dirty.set(true);
            true
        }
        Err(error) => {
            state.notify(Toast::error(format!("Load failed: {error}")));
            false
        }
    }
}

/// Enters Print mode, marking the design dirty so its print bitmap re-renders, and
/// recording where the Print view's Back button should return to.
fn enter_print(state: &AppState, back_to: Overlay) {
    let mut dirty = state.dirty;
    let mut print_return = state.print_return;
    let mut overlay = state.overlay;
    dirty.set(true);
    print_return.set(back_to);
    overlay.set(Overlay::Print);
}

/// Leaves Print mode for whichever view opened it.
fn exit_print(state: &AppState) {
    let target = *state.print_return.peek();
    let mut overlay = state.overlay;
    overlay.set(target);
}

/// Closes the current overlay and switches to the Printers tab.
fn go_to_printers(state: &AppState) {
    let mut overlay = state.overlay;
    let mut screen = state.screen;
    overlay.set(Overlay::None);
    screen.set(Screen::Printers);
}

/// Persists the working design to its template id (from `label_id`, generating one if unset)
/// and refreshes the template list. Returns `true` on success; toasts on failure.
fn persist_design(state: &AppState) -> bool {
    let mut label_id = state.label_id;
    let existing = label_id.peek().clone();
    let id = existing.unwrap_or_else(|| {
        let id = templates::new_id();
        label_id.set(Some(id.clone()));
        id
    });
    let name = state.label_name.peek().clone().unwrap_or_default();
    let label = *state.label.peek();
    let gap = *state.gap.peek();
    let shape = *state.shape.peek();
    let orientation = *state.orientation.peek();
    match templates::save(&id, &name, label, gap, shape, orientation, &state.elements.peek()) {
        Ok(()) => {
            let mut list = state.templates;
            list.set(templates::entries(*state.model.peek()));
            true
        }
        Err(error) => {
            state.notify(Toast::error(format!("Save failed: {error}")));
            false
        }
    }
}

/// Saves the working design, confirming with a toast.
fn save_design(state: &AppState) {
    if persist_design(state) {
        state.notify(Toast::success("Template saved."));
    }
}

/// Leaves Design mode for the Templates tab, auto-saving a non-empty design so work isn't
/// lost on the way out.
fn exit_design(state: &AppState) {
    if !state.elements.peek().is_empty() {
        persist_design(state);
    }
    let mut overlay = state.overlay;
    overlay.set(Overlay::None);
}

/// Renames the template `id` to `new_name` (in place — the id is unchanged) and refreshes the
/// template list. Skips an empty name.
fn rename_template(state: &AppState, id: &str, new_name: &str) {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return;
    }
    match templates::rename(id, new_name) {
        Ok(()) => {
            let mut list = state.templates;
            list.set(templates::entries(*state.model.peek()));
            state.notify(Toast::success("Template renamed."));
        }
        Err(error) => state.notify(Toast::error(format!("Rename failed: {error}"))),
    }
}

fn delete_template(state: &AppState, id: &str) {
    match templates::delete(id) {
        Ok(()) => {
            let mut list = state.templates;
            list.set(templates::entries(*state.model.peek()));
            state.notify(Toast::info("Template deleted."));
        }
        Err(error) => state.notify(Toast::error(format!("Delete failed: {error}"))),
    }
}

/// Deletes the template `id` and returns from the detail overlay to the Templates tab.
fn delete_template_from_detail(state: &AppState, id: &str) {
    delete_template(state, id);
    let mut overlay = state.overlay;
    overlay.set(Overlay::None);
}

/// Validates the medium form, saves the medium, and refreshes the library. Returns whether it
/// was saved; toasts and returns `false` on invalid input or a save error.
fn add_medium(
    state: &AppState,
    name: &str,
    width: &str,
    height: &str,
    gap: &str,
    shape: editor::Shape,
) -> bool {
    let (Ok(width_mm), Ok(height_mm)) = (width.trim().parse::<f32>(), height.trim().parse::<f32>())
    else {
        state.notify(Toast::error("Width and height must be numbers."));
        return false;
    };
    if !(width_mm > 0.0 && height_mm > 0.0) {
        state.notify(Toast::error("Width and height must be positive."));
        return false;
    }
    let gap_mm = gap.trim().parse::<f32>().unwrap_or(0.0).max(0.0);
    let name = name.trim();
    let name = if name.is_empty() {
        format!("{width_mm}×{height_mm} mm")
    } else {
        name.to_owned()
    };
    let medium = Medium {
        id: medium::new_id(),
        author: medium::Author::Mine,
        name,
        width_mm,
        height_mm,
        gap_mm,
        shape,
    };
    match medium::save(&medium) {
        Ok(()) => {
            let mut media = state.media;
            media.set(medium::all());
            state.notify(Toast::success("Medium saved."));
            true
        }
        Err(error) => {
            state.notify(Toast::error(format!("Save failed: {error}")));
            false
        }
    }
}

fn delete_medium(state: &AppState, id: &str) {
    match medium::delete(id) {
        Ok(()) => {
            let mut media = state.media;
            media.set(medium::all());
            state.notify(Toast::info("Medium deleted."));
        }
        Err(error) => state.notify(Toast::error(format!("Delete failed: {error}"))),
    }
}

fn start_print(state: &AppState) {
    let mut printing = state.printing;
    let mac = state.connection.read().connected_mac().map(str::to_owned);
    let payload = state.bitmap.read().clone();
    if let (Some(mac), Some(payload)) = (mac, payload) {
        let label = *state.label.read();
        let canvas = *state.canvas.read();
        let job = PrintJob::new(
            *state.model.read(),
            (label.w, label.h),
            (canvas.w, canvas.h),
        );
        let options = PrintOptions {
            density: *state.density.read(),
            copies: *state.copies.read(),
            gap_mm: *state.gap.read(),
            gap_offset_mm: 0.0,
        };
        printing.set(true);
        state.notify(Toast::info("Printing…"));
        platform::start_print(mac, job, payload, options);
    }
}

