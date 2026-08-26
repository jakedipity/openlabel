//! The full-screen label editor (the Design overlay): the canvas, gesture handling, and the
//! per-tool editing controls. Reached from the Templates tab via a print medium.

use base64::Engine;
use dioxus::prelude::*;
use dioxus_icons::lucide::{ArrowUpDown, Layers, Pencil, Plus};

use crate::editor::{self, HAlign, VAlign};
use crate::state::{AppState, Overlay, Toast};
use crate::{logic, platform};

use super::{enter_print, exit_design, save_design};

/// Encodes an imported SVG source as a data URI so it can be shown in an `<image>`.
fn svg_data_uri(source: &str) -> String {
    format!(
        "data:image/svg+xml;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(source)
    )
}

/// The active canvas gesture. Single-finger drags move an element or pan the canvas;
/// two-finger pinches scale the selected element, or zoom/pan the canvas when nothing is
/// selected. `last_*` values carry the previous frame's reference point (element positions
/// in dots, canvas positions in CSS px).
#[derive(Clone, Copy, PartialEq)]
enum Gesture {
    Idle,
    DragElement {
        index: usize,
        last_x: f32,
        last_y: f32,
    },
    Pan {
        last_x: f32,
        last_y: f32,
    },
    PinchObject {
        index: usize,
        last_dist: f32,
    },
    PinchCanvas {
        last_dist: f32,
        last_cx: f32,
        last_cy: f32,
    },
}

/// A pointer currently down on the canvas: its id and position in canvas CSS px.
#[derive(Clone, Copy, PartialEq)]
struct Pointer {
    id: i32,
    x: f32,
    y: f32,
}

impl Pointer {
    fn point(self) -> (f32, f32) {
        (self.x, self.y)
    }
}

/// The editor's viewport + gesture signals, bundled so the pointer handlers can share them.
#[derive(Clone, Copy)]
struct ViewCtx {
    canvas_w: Signal<f32>,
    canvas_h: Signal<f32>,
    zoom: Signal<f32>,
    pan: Signal<(f32, f32)>,
    pointers: Signal<Vec<Pointer>>,
    gesture: Signal<Gesture>,
}

/// Tool groups in the editor's bottom board, switched by the tool-tab strip.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Add,
    Layers,
    Edit,
    Arrange,
}

impl Tool {
    const ALL: [Tool; 4] = [Tool::Add, Tool::Layers, Tool::Edit, Tool::Arrange];

    fn label(self) -> &'static str {
        match self {
            Tool::Add => "Add",
            Tool::Layers => "Layers",
            Tool::Edit => "Edit",
            Tool::Arrange => "Arrange",
        }
    }

    fn icon(self) -> Element {
        match self {
            Tool::Add => rsx! { Plus { size: 18 } },
            Tool::Layers => rsx! { Layers { size: 18 } },
            Tool::Edit => rsx! { Pencil { size: 18 } },
            Tool::Arrange => rsx! { ArrowUpDown { size: 18 } },
        }
    }
}

/// The dedicated full-screen label editor: a large canvas plus a bottom board whose tool
/// tabs swap the visible controls (so nothing stacks vertically or scrolls off-screen).
#[component]
pub fn EditorPage() -> Element {
    let state = use_context::<AppState>();
    let mut tool = use_signal(|| Tool::Add);
    let name = state.label_name.read().clone().unwrap_or_default();

    // Canvas geometry (CSS px, measured on mount), viewport transform, and gesture state.
    let mut canvas_w = use_signal(|| 0.0_f32);
    let mut canvas_h = use_signal(|| 0.0_f32);
    let zoom = use_signal(|| 1.0_f32);
    let pan = use_signal(|| (0.0_f32, 0.0_f32));
    let pointers = use_signal(Vec::<Pointer>::new);
    let gesture = use_signal(|| Gesture::Idle);
    let view = ViewCtx {
        canvas_w,
        canvas_h,
        zoom,
        pan,
        pointers,
        gesture,
    };
    let zoom_value = *zoom.read();
    let (pan_x, pan_y) = *pan.read();
    let label = *state.label.read();
    let editable = *state.canvas.read();
    let shape = *state.shape.read();
    let orientation = *state.orientation.read();
    let (ox, oy) = editor::editable_offset(label, editable);
    let rotate = orientation.svg_transform(label);
    // The artboard is fit to the rotated display box; elements live in the inset editable
    // canvas, drawn in label coordinates and rotated by the view transform.
    let (artboard_scale, artboard_x, artboard_y) =
        logic::artboard(*canvas_w.read(), *canvas_h.read(), orientation.display(label));

    let selected_index = *state.selected.read();
    let selected_edit =
        selected_index.and_then(|i| state.elements.read().get(i).map(editor::Element::edit_info));
    let selection = selected_index.and_then(|i| {
        state.elements.read().get(i).map(|element| {
            (
                element.bbox(),
                element.orientation().to_canvas_transform(editable),
            )
        })
    });
    // The current view's frame, for placing the empty-state hint upright in the view.
    let view_frame = orientation.display(editable);
    let view_frame_transform = orientation.to_canvas_transform(editable);
    let element_count = state.elements.read().len();
    let active_tool = *tool.read();

    rsx! {
        div { class: "editor",
            header { class: "editor-topbar",
                button { class: "btn small ghost",
                    onclick: move |_| exit_design(&state),
                    "Back"
                }
                span { class: "editor-title", "{name}" }
                div { class: "row",
                    button { class: "btn small ghost",
                        onclick: move |_| rotate_view(&state),
                        "Rotate"
                    }
                    button { class: "btn small ghost",
                        onclick: move |_| save_design(&state),
                        "Save"
                    }
                    button { class: "btn small primary",
                        onclick: move |_| enter_print(&state, Overlay::Design),
                        "Print"
                    }
                }
            }

            div {
                class: "editor-canvas-wrap",
                onmounted: move |event| async move {
                    if let Ok(rect) = event.get_client_rect().await {
                        canvas_w.set(logic::as_f32(rect.width()));
                        canvas_h.set(logic::as_f32(rect.height()));
                    }
                },
                onpointerdown: move |event| {
                    let point = event.element_coordinates();
                    gesture_down(&state, view, event.pointer_id(), point.x, point.y);
                },
                onpointermove: move |event| {
                    let point = event.element_coordinates();
                    gesture_move(&state, view, event.pointer_id(), point.x, point.y);
                },
                onpointerup: move |event| gesture_up(&state, view, event.pointer_id()),
                onpointerleave: move |event| gesture_up(&state, view, event.pointer_id()),
                onpointercancel: move |event| gesture_up(&state, view, event.pointer_id()),

                svg {
                    class: "workspace",
                    g {
                        "transform": "translate({pan_x} {pan_y}) scale({zoom_value}) translate({artboard_x} {artboard_y}) scale({artboard_scale}) {rotate}",

                        // The physical label: its die-cut shape with the unprintable margin
                        // greyed and the editable (printable) area marked.
                        {label_artboard(shape, label.w, label.h, ox, oy, editable)}

                        // Elements live in the editable canvas, inset within the label.
                        g { "transform": "translate({ox} {oy})",
                            for (index, element) in state.elements.read().iter().enumerate() {
                                {
                                    // Each element is authored in its own orientation's frame;
                                    // map it into the editable canvas. The view rotation on the
                                    // workspace then composes on top.
                                    let transform = element.orientation().to_canvas_transform(editable);
                                    rsx! {
                                        g { key: "{index}", "transform": "{transform}",
                                            match element {
                                                editor::Element::Text { content, x, y, font_size, bold, anchor, .. } => rsx! {
                                                    text {
                                                        "x": "{x}",
                                                        "y": "{y}",
                                                        "font-size": "{font_size}",
                                                        "font-family": "monospace",
                                                        "font-weight": if *bold { "bold" } else { "normal" },
                                                        "text-anchor": "{anchor.text_anchor()}",
                                                        "fill": "black",
                                                        "{content}"
                                                    }
                                                },
                                                editor::Element::Svg { source, x, y, width, height, .. } => rsx! {
                                                    image {
                                                        "href": "{svg_data_uri(source)}",
                                                        "x": "{x}",
                                                        "y": "{y}",
                                                        "width": "{width}",
                                                        "height": "{height}",
                                                        "preserveAspectRatio": "xMidYMid meet",
                                                    }
                                                },
                                            }
                                        }
                                    }
                                }
                            }

                            if let Some(((bx, by, bw, bh), transform)) = selection {
                                rect {
                                    "transform": "{transform}",
                                    "x": "{bx}",
                                    "y": "{by}",
                                    "width": "{bw}",
                                    "height": "{bh}",
                                    "fill": "none",
                                    "stroke": "#2563eb",
                                    "stroke-width": "1",
                                    "vector-effect": "non-scaling-stroke",
                                }
                            }

                            if state.elements.read().is_empty() {
                                g { "transform": "{view_frame_transform}",
                                    text {
                                        "x": "{view_frame.w / 2.0}",
                                        "y": "{view_frame.h / 2.0}",
                                        "text-anchor": "middle",
                                        "font-size": "{view_frame.h * 0.09}",
                                        "fill": "#9ca3af",
                                        "Add text or an SVG to start"
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "board",
                div { class: "tool-panel",
                    match active_tool {
                        Tool::Add => rsx! {
                            div { class: "tool-row",
                                button { class: "btn block", onclick: move |_| add_text(&state), "Add text" }
                                button { class: "btn block", onclick: move |_| add_svg(&state), "Add SVG" }
                            }
                            p { class: "muted small", "Tap an element on the canvas to select it, then drag to move." }
                        },
                        Tool::Layers => rsx! {
                            if element_count == 0 {
                                p { class: "muted small", "Nothing on the label yet — use Add." }
                            } else {
                                div { class: "layer-list",
                                    for (index, element) in state.elements.read().iter().enumerate() {
                                        button {
                                            key: "{index}",
                                            class: if Some(index) == selected_index { "list-item selected" } else { "list-item" },
                                            onclick: move |_| { let mut selected = state.selected; selected.set(Some(index)); },
                                            div {
                                                div { class: "strong", "{element.summary()}" }
                                                div { class: "muted small", {element_kind(element)} }
                                            }
                                        }
                                    }
                                }
                            }
                        },
                        Tool::Edit => rsx! {
                            if let Some(info) = selected_edit.clone() {
                                if info.is_text {
                                    input {
                                        class: "text-input",
                                        value: "{info.text}",
                                        oninput: move |event| set_text_content(&state, event.value()),
                                    }
                                    button { class: if info.bold { "btn small primary" } else { "btn small" },
                                        onclick: move |_| toggle_bold(&state),
                                        if info.bold { "Bold: on" } else { "Bold: off" }
                                    }
                                } else {
                                    p { class: "muted small", "SVG: {info.name}" }
                                }
                                div { class: "control",
                                    div { class: "row between",
                                        span { class: "field-label", if info.is_text { "Font size" } else { "Size" } }
                                        span { class: "step-value", "{info.scale:.0}" }
                                    }
                                    input {
                                        r#type: "range",
                                        min: "1",
                                        max: "{editable.h}",
                                        value: "{info.scale}",
                                        class: "slider",
                                        oninput: move |event| {
                                            if let Ok(value) = event.value().parse::<f32>() {
                                                set_scale(&state, value);
                                            }
                                        },
                                    }
                                }
                            } else {
                                p { class: "muted small", "Tap an element on the canvas to edit it." }
                            }
                        },
                        Tool::Arrange => rsx! {
                            if selected_edit.is_some() {
                                span { class: "field-label", "Align" }
                                div { class: "seg",
                                    button { class: "btn small", onclick: move |_| align_h(&state, HAlign::Left), "Left" }
                                    button { class: "btn small", onclick: move |_| align_h(&state, HAlign::Center), "Center" }
                                    button { class: "btn small", onclick: move |_| align_h(&state, HAlign::Right), "Right" }
                                }
                                div { class: "seg",
                                    button { class: "btn small", onclick: move |_| align_v(&state, VAlign::Top), "Top" }
                                    button { class: "btn small", onclick: move |_| align_v(&state, VAlign::Middle), "Middle" }
                                    button { class: "btn small", onclick: move |_| align_v(&state, VAlign::Bottom), "Bottom" }
                                }
                                div { class: "seg",
                                    button { class: "btn small",
                                        disabled: selected_index == Some(element_count.saturating_sub(1)),
                                        onclick: move |_| bring_forward(&state),
                                        "Forward"
                                    }
                                    button { class: "btn small",
                                        disabled: selected_index == Some(0),
                                        onclick: move |_| send_back(&state),
                                        "Back"
                                    }
                                    button { class: "btn ghost small", onclick: move |_| delete_selected(&state), "Delete" }
                                }
                                div { class: "seg",
                                    button { class: "btn small", onclick: move |_| fit_selected(&state), "Fit to label" }
                                }
                            } else {
                                p { class: "muted small", "Select an element to align, reorder, or delete it." }
                            }
                        },
                    }
                }

                nav { class: "tool-tabs",
                    for entry in Tool::ALL {
                        button {
                            class: if entry == active_tool { "ttab active" } else { "ttab" },
                            onclick: move |_| tool.set(entry),
                            span { class: "ttab-icon", {entry.icon()} }
                            span { class: "ttab-label", "{entry.label()}" }
                        }
                    }
                }
            }
        }
    }
}

fn element_kind(element: &editor::Element) -> &'static str {
    match element {
        editor::Element::Text { .. } => "Text",
        editor::Element::Svg { .. } => "SVG",
    }
}

/// A label `shape` on a `w` x `h` canvas with the given `fill` and optional stroke colour.
fn shape_el(shape: editor::Shape, w: f32, h: f32, fill: &'static str, stroke: &'static str) -> Element {
    let stroke_width = if stroke == "none" { "0" } else { "1" };
    match shape {
        editor::Shape::Rectangle => rsx! {
            rect {
                "x": "0", "y": "0", "width": "{w}", "height": "{h}",
                "fill": fill, "stroke": stroke, "stroke-width": stroke_width,
                "vector-effect": "non-scaling-stroke",
            }
        },
        editor::Shape::Rounded => {
            let r = w.min(h) * 0.12;
            rsx! {
                rect {
                    "x": "0", "y": "0", "width": "{w}", "height": "{h}", "rx": "{r}",
                    "fill": fill, "stroke": stroke, "stroke-width": stroke_width,
                    "vector-effect": "non-scaling-stroke",
                }
            }
        }
        editor::Shape::Circle => {
            let (cx, cy) = (w / 2.0, h / 2.0);
            rsx! {
                ellipse {
                    "cx": "{cx}", "cy": "{cy}", "rx": "{cx}", "ry": "{cy}",
                    "fill": fill, "stroke": stroke, "stroke-width": stroke_width,
                    "vector-effect": "non-scaling-stroke",
                }
            }
        }
    }
}

/// The editor artboard: the physical label (its die-cut `shape` at `w` x `h`) with the
/// unprintable margin greyed and the `editable` printable area (inset at `ox`, `oy`) marked.
/// Elements draw on top, inside the editable area.
fn label_artboard(
    shape: editor::Shape,
    w: f32,
    h: f32,
    ox: f32,
    oy: f32,
    editable: editor::Canvas,
) -> Element {
    rsx! {
        // The full label, filled as unprintable margin by default.
        {shape_el(shape, w, h, "#e5e7eb", "none")}
        // The editable (printable) area.
        rect { "x": "{ox}", "y": "{oy}", "width": "{editable.w}", "height": "{editable.h}", "fill": "white" }
        // The die-cut outline, then the printable-area frame, both on top.
        {shape_el(shape, w, h, "none", "#94a3b8")}
        rect {
            "x": "{ox}", "y": "{oy}", "width": "{editable.w}", "height": "{editable.h}",
            "fill": "none", "stroke": "#2563eb", "stroke-width": "1",
            "stroke-dasharray": "3 2", "vector-effect": "non-scaling-stroke",
        }
    }
}
/// Edits the element at `index` in place (used by drag/pinch, which already know the
/// index). Doesn't mark the design dirty — the gesture commits one re-render on pointer-up.
fn edit_index(state: &AppState, index: usize, edit: impl FnOnce(&mut editor::Element)) {
    let mut elements = state.elements;
    let mut guard = elements.write();
    if let Some(element) = guard.get_mut(index) {
        edit(element);
    }
}

/// Pointer down: start dragging an element, panning, or pinching (see [`Gesture`]).
fn gesture_down(state: &AppState, view: ViewCtx, id: i32, css_x: f64, css_y: f64) {
    let (cx, cy) = (logic::as_f32(css_x), logic::as_f32(css_y));
    let mut pointers = view.pointers;
    let mut list = pointers.peek().clone();
    list.retain(|p| p.id != id);
    list.push(Pointer { id, x: cx, y: cy });
    pointers.set(list.clone());

    let mut gesture = view.gesture;
    if list.len() == 1 {
        let dots = logic::canvas_dots(
            (css_x, css_y),
            (*view.canvas_w.peek(), *view.canvas_h.peek()),
            *view.zoom.peek(),
            *view.pan.peek(),
            *state.label.peek(),
            *state.orientation.peek(),
        );
        if let Some((lx, ly)) = dots {
            let editable = *state.canvas.peek();
            let (ox, oy) = editor::editable_offset(*state.label.peek(), editable);
            let (dx, dy) = (lx - ox, ly - oy);
            if let Some(index) = logic::hit_test(&state.elements.peek(), dx, dy, editable) {
                // Track the drag in the element's own orientation frame.
                let (last_x, last_y) = element_orientation(state, index).to_frame(dx, dy, editable);
                let mut selected = state.selected;
                selected.set(Some(index));
                gesture.set(Gesture::DragElement {
                    index,
                    last_x,
                    last_y,
                });
            } else {
                gesture.set(Gesture::Pan {
                    last_x: cx,
                    last_y: cy,
                });
            }
        }
    } else if list.len() >= 2 {
        let (a, b) = (list[0].point(), list[1].point());
        let dist = logic::distance(a, b);
        if let Some(index) = *state.selected.peek() {
            gesture.set(Gesture::PinchObject {
                index,
                last_dist: dist,
            });
        } else {
            let (cx, cy) = logic::midpoint(a, b);
            gesture.set(Gesture::PinchCanvas {
                last_dist: dist,
                last_cx: cx,
                last_cy: cy,
            });
        }
    }
}

/// Pointer move: apply the active gesture.
fn gesture_move(state: &AppState, view: ViewCtx, id: i32, css_x: f64, css_y: f64) {
    let (cx, cy) = (logic::as_f32(css_x), logic::as_f32(css_y));
    let mut pointers = view.pointers;
    let mut list = pointers.peek().clone();
    let mut found = false;
    for p in &mut list {
        if p.id == id {
            p.x = cx;
            p.y = cy;
            found = true;
        }
    }
    if !found {
        return;
    }
    pointers.set(list.clone());

    let mut gesture = view.gesture;
    let current = *gesture.peek();
    match current {
        Gesture::Idle => {}
        Gesture::DragElement {
            index,
            last_x,
            last_y,
        } => {
            let editable = *state.canvas.peek();
            let dots = logic::canvas_dots(
                (css_x, css_y),
                (*view.canvas_w.peek(), *view.canvas_h.peek()),
                *view.zoom.peek(),
                *view.pan.peek(),
                *state.label.peek(),
                *state.orientation.peek(),
            );
            if let Some((lx, ly)) = dots {
                let (ox, oy) = editor::editable_offset(*state.label.peek(), editable);
                let (dx, dy) = (lx - ox, ly - oy);
                // Move the element in its own orientation frame.
                let orientation = element_orientation(state, index);
                let oriented = orientation.display(editable);
                let (fx, fy) = orientation.to_frame(dx, dy, editable);
                edit_index(state, index, move |el| el.nudge(fx - last_x, fy - last_y, oriented));
                gesture.set(Gesture::DragElement {
                    index,
                    last_x: fx,
                    last_y: fy,
                });
            }
        }
        Gesture::Pan { last_x, last_y } => {
            let mut pan = view.pan;
            let (px, py) = *pan.peek();
            pan.set((px + (cx - last_x), py + (cy - last_y)));
            gesture.set(Gesture::Pan {
                last_x: cx,
                last_y: cy,
            });
        }
        Gesture::PinchObject { index, last_dist } => {
            if list.len() >= 2 {
                let dist = logic::distance(list[0].point(), list[1].point());
                if last_dist > 0.0 {
                    let ratio = dist / last_dist;
                    let canvas = element_orientation(state, index).display(*state.canvas.peek());
                    edit_index(state, index, |el| el.set_scale(el.scale() * ratio, canvas));
                }
                gesture.set(Gesture::PinchObject {
                    index,
                    last_dist: dist,
                });
            }
        }
        Gesture::PinchCanvas {
            last_dist,
            last_cx,
            last_cy,
        } => {
            if list.len() >= 2 {
                pinch_canvas(view, &list, last_dist, (last_cx, last_cy));
            }
        }
    }
}

/// Two-finger pinch with nothing selected: zoom/pan the canvas around the pinch center.
fn pinch_canvas(view: ViewCtx, list: &[Pointer], last_dist: f32, last_center: (f32, f32)) {
    let a = list[0].point();
    let b = list[1].point();
    let dist = logic::distance(a, b);
    let center = logic::midpoint(a, b);
    let ratio = if last_dist > 0.0 { dist / last_dist } else { 1.0 };
    let (new_zoom, base_pan) = logic::zoom_around(*view.zoom.peek(), *view.pan.peek(), ratio, center);
    let mut zoom = view.zoom;
    let mut pan = view.pan;
    let mut gesture = view.gesture;
    zoom.set(new_zoom);
    pan.set((
        base_pan.0 + (center.0 - last_center.0),
        base_pan.1 + (center.1 - last_center.1),
    ));
    gesture.set(Gesture::PinchCanvas {
        last_dist: dist,
        last_cx: center.0,
        last_cy: center.1,
    });
}

/// Pointer up/cancel/leave: drop the pointer and end or downgrade the gesture, committing
/// a re-render for the print bitmap if an element was manipulated.
fn gesture_up(state: &AppState, view: ViewCtx, id: i32) {
    let mut pointers = view.pointers;
    let mut list = pointers.peek().clone();
    list.retain(|p| p.id != id);
    pointers.set(list.clone());

    let mut gesture = view.gesture;
    if matches!(
        *gesture.peek(),
        Gesture::DragElement { .. } | Gesture::PinchObject { .. }
    ) {
        let mut dirty = state.dirty;
        dirty.set(true);
    }
    if list.is_empty() {
        gesture.set(Gesture::Idle);
    } else if list.len() == 1 {
        // A finger remains after a pinch — continue as a canvas pan.
        gesture.set(Gesture::Pan {
            last_x: list[0].x,
            last_y: list[0].y,
        });
    }
}

/// The orientation of the element at `index`, or the default.
fn element_orientation(state: &AppState, index: usize) -> editor::Orientation {
    state
        .elements
        .peek()
        .get(index)
        .map_or_else(editor::Orientation::default, editor::Element::orientation)
}

/// The oriented editable canvas the selected element is authored in.
fn selected_canvas(state: &AppState) -> editor::Canvas {
    let editable = *state.canvas.peek();
    (*state.selected.peek()).map_or(editable, |i| element_orientation(state, i).display(editable))
}

fn fit_selected(state: &AppState) {
    let canvas = selected_canvas(state);
    edit_selected(state, move |element| element.fit_to_label(canvas));
}

fn add_text(state: &AppState) {
    let orientation = *state.orientation.peek();
    let canvas = orientation.display(*state.canvas.peek());
    let mut elements = state.elements;
    let mut selected = state.selected;
    let mut dirty = state.dirty;
    elements.write().push(editor::Element::text(canvas, orientation));
    selected.set(Some(elements.peek().len() - 1));
    dirty.set(true);
}

fn add_svg(state: &AppState) {
    platform::request_pick_svg();
    state.notify(Toast::info("Opening file picker…"));
}

/// Applies `edit` to the selected element and marks the design for re-render.
fn edit_selected(state: &AppState, edit: impl FnOnce(&mut editor::Element)) {
    let Some(index) = *state.selected.peek() else {
        return;
    };
    let mut elements = state.elements;
    if let Some(element) = elements.write().get_mut(index) {
        edit(element);
    }
    let mut dirty = state.dirty;
    dirty.set(true);
}

fn align_h(state: &AppState, align: HAlign) {
    let canvas = selected_canvas(state);
    edit_selected(state, move |element| element.align_h(align, canvas));
}

fn align_v(state: &AppState, align: VAlign) {
    let canvas = selected_canvas(state);
    edit_selected(state, move |element| element.align_v(align, canvas));
}

fn set_scale(state: &AppState, value: f32) {
    let canvas = selected_canvas(state);
    edit_selected(state, move |element| element.set_scale(value, canvas));
}

fn toggle_bold(state: &AppState) {
    edit_selected(state, |element| {
        if let editor::Element::Text { bold, .. } = element {
            *bold = !*bold;
        }
    });
}

fn set_text_content(state: &AppState, value: String) {
    edit_selected(state, |element| {
        if let editor::Element::Text { content, .. } = element {
            *content = value;
        }
    });
}

fn delete_selected(state: &AppState) {
    let Some(index) = *state.selected.peek() else {
        return;
    };
    let mut elements = state.elements;
    if index < elements.peek().len() {
        elements.write().remove(index);
    }
    let mut selected = state.selected;
    let mut dirty = state.dirty;
    selected.set(None);
    dirty.set(true);
}

fn bring_forward(state: &AppState) {
    let Some(index) = *state.selected.peek() else {
        return;
    };
    let mut elements = state.elements;
    if index + 1 < elements.peek().len() {
        elements.write().swap(index, index + 1);
        let mut selected = state.selected;
        let mut dirty = state.dirty;
        selected.set(Some(index + 1));
        dirty.set(true);
    }
}

fn send_back(state: &AppState) {
    let Some(index) = *state.selected.peek() else {
        return;
    };
    if index == 0 {
        return;
    }
    let mut elements = state.elements;
    elements.write().swap(index, index - 1);
    let mut selected = state.selected;
    let mut dirty = state.dirty;
    selected.set(Some(index - 1));
    dirty.set(true);
}
/// Rotates the editor view a quarter-turn (the design data is unchanged).
fn rotate_view(state: &AppState) {
    let mut orientation = state.orientation;
    let next = orientation.peek().cycled();
    orientation.set(next);
}
