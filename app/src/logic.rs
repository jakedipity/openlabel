//! Pure UI logic, decoupled from Dioxus signals so it can be unit-tested directly.
//!
//! [`reduce`] turns a background [`OpEvent`] plus the current connection into a list of
//! [`Effect`]s the caller applies to state. The geometry/lifecycle helpers ([`hit_test`],
//! [`canvas_dots`], [`distance`], [`midpoint`], [`zoom_around`], [`next_scan`]) hold the
//! arithmetic the canvas gestures and scan loop depend on. None of this touches signals or
//! the Dioxus runtime.

use openlabel_core::PrinterModel;

use crate::editor::{Canvas, Element, Orientation};
use crate::platform::OpEvent;
use crate::state::{ConnectionState, Diagnostics, Toast};

/// A state change produced by [`reduce`], applied to signals by the caller.
#[derive(Debug, PartialEq)]
pub enum Effect {
    SetConnection(ConnectionState),
    /// Adopts the connected printer's model, which every later geometry decision reads.
    SetModel(PrinterModel),
    /// Records the device at this address as a confirmed printer.
    RememberPrinter(String),
    SetDiagnostics(Option<Diagnostics>),
    SetPrinting(bool),
    SetLabel {
        generation: u64,
        preview_png: Vec<u8>,
        bitmap: Vec<u8>,
    },
    Notify(Toast),
}

/// Folds a background-operation event into state changes, given the current connection.
///
/// Diagnostics that arrive after a disconnect are dropped (they'd otherwise paint stale
/// readings onto a printer the user has left).
pub fn reduce(connection: &ConnectionState, event: OpEvent) -> Vec<Effect> {
    match event {
        OpEvent::Connected { mac, diagnostics } => vec![
            Effect::SetConnection(ConnectionState::Connected(mac.clone())),
            Effect::SetModel(diagnostics.model),
            Effect::SetDiagnostics(Some(diagnostics)),
            Effect::RememberPrinter(mac),
            Effect::Notify(Toast::success("Connected.")),
        ],
        OpEvent::ConnectFailed(error) => vec![
            Effect::SetConnection(ConnectionState::Disconnected),
            Effect::Notify(Toast::error(format!("Connect failed: {error}"))),
        ],
        OpEvent::Diagnostics(data) => {
            if connection.is_connected() {
                vec![
                    Effect::SetDiagnostics(Some(data)),
                    Effect::Notify(Toast::success("Status updated.")),
                ]
            } else {
                Vec::new()
            }
        }
        OpEvent::DiagnosticsFailed(error) => {
            vec![Effect::Notify(Toast::error(format!(
                "Status failed: {error}"
            )))]
        }
        OpEvent::Printed => vec![
            Effect::SetPrinting(false),
            Effect::Notify(Toast::success("Printed.")),
        ],
        OpEvent::PrintFailed(error) => vec![
            Effect::SetPrinting(false),
            Effect::Notify(Toast::error(format!("Print failed: {error}"))),
        ],
        OpEvent::AddPrinterFailed(error) => vec![
            Effect::SetConnection(ConnectionState::Disconnected),
            Effect::Notify(Toast::error(format!("Could not add printer: {error}"))),
        ],
        OpEvent::LabelRendered {
            generation,
            preview_png,
            bitmap,
        } => {
            vec![Effect::SetLabel {
                generation,
                preview_png,
                bitmap,
            }]
        }
        OpEvent::LabelFailed(error) => vec![Effect::Notify(Toast::error(error))],
    }
}

/// Returns the top-most element containing the editable-canvas point `(px, py)`, if any.
/// Each element is authored in its own orientation's frame, so the point is mapped into that
/// frame before the box test. Later elements paint on top, so the search runs back-to-front.
pub fn hit_test(elements: &[Element], px: f32, py: f32, editable: Canvas) -> Option<usize> {
    elements
        .iter()
        .enumerate()
        .rev()
        .find(|(_, element)| {
            let (ex, ey) = element.orientation().to_frame(px, py, editable);
            element.contains(ex, ey)
        })
        .map(|(index, _)| index)
}

/// Distance between two points.
pub fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    (dx * dx + dy * dy).sqrt()
}

/// Midpoint of two points.
pub fn midpoint(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (f32::midpoint(a.0, b.0), f32::midpoint(a.1, b.1))
}

/// Applies a zoom `ratio` about `center` (in canvas CSS px), returning the new zoom
/// (clamped) and pan that keeps `center` fixed on screen.
pub fn zoom_around(
    zoom: f32,
    pan: (f32, f32),
    ratio: f32,
    center: (f32, f32),
) -> (f32, (f32, f32)) {
    let new_zoom = (zoom * ratio).clamp(0.5, 8.0);
    let k = new_zoom / zoom;
    let pan = (
        center.0 - (center.0 - pan.0) * k,
        center.1 - (center.1 - pan.1) * k,
    );
    (new_zoom, pan)
}

/// Decrements the scan countdown, returning the new value and whether the scan finished.
pub fn next_scan(ticks: u8) -> (u8, bool) {
    let remaining = ticks.saturating_sub(1);
    (remaining, remaining == 0)
}

/// Whether a completed render tagged `generation` is still the latest one requested
/// (`latest`). A slower earlier render arriving after a newer edit is discarded.
pub fn accept_render(generation: u64, latest: u64) -> bool {
    generation == latest
}

#[allow(clippy::cast_possible_truncation)]
pub fn as_f32(value: f64) -> f32 {
    value as f32
}

/// Placement of the label artboard within a `view_w` x `view_h` workspace (CSS px) at
/// zoom 1: returns `(scale, offset_x, offset_y)` where `scale` is CSS px per label dot and
/// the offset centers the label with a margin. `scale` is 0 before the view is measured.
pub fn artboard(view_w: f32, view_h: f32, canvas: Canvas) -> (f32, f32, f32) {
    const MARGIN: f32 = 12.0;
    if view_w <= 0.0 || view_h <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let scale = ((view_w - 2.0 * MARGIN) / canvas.w)
        .min((view_h - 2.0 * MARGIN) / canvas.h)
        .max(0.0);
    let offset_x = (view_w - canvas.w * scale) / 2.0;
    let offset_y = (view_h - canvas.h * scale) / 2.0;
    (scale, offset_x, offset_y)
}

/// Converts a pointer's workspace-relative CSS coordinates to label dots, inverting the
/// artboard placement and the `zoom`/`pan` transform. Returns `None` before the view has
/// been measured.
pub fn canvas_dots(
    css: (f64, f64),
    view: (f32, f32),
    zoom: f32,
    pan: (f32, f32),
    label: Canvas,
    orientation: Orientation,
) -> Option<(f32, f32)> {
    // The artboard is fit to the rotated display box; map back through it, then un-rotate.
    let display = orientation.display(label);
    let (scale, offset_x, offset_y) = artboard(view.0, view.1, display);
    if scale <= 0.0 || zoom <= 0.0 {
        return None;
    }
    let x = ((as_f32(css.0) - pan.0) / zoom - offset_x) / scale;
    let y = ((as_f32(css.1) - pan.1) / zoom - offset_y) / scale;
    Some(orientation.to_label(x, y, label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Battery, Health, ToastKind};

    fn diagnostics() -> Diagnostics {
        Diagnostics {
            model: PrinterModel::NelkoP21,
            readiness: "Ready".to_owned(),
            health: Health::Ready,
            label: Some((14, 40)),
            paper: Some("Gapped".to_owned()),
            battery: Some(Battery {
                percent: 80,
                charging: false,
            }),
        }
    }

    fn svg(x: f32, y: f32, w: f32, h: f32) -> Element {
        Element::Svg {
            name: "e".to_owned(),
            source: r#"<svg viewBox="0 0 10 10"></svg>"#.to_owned(),
            x,
            y,
            width: w,
            height: h,
            orientation: Orientation::Deg0,
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn connected_applies_the_first_reading_records_the_printer_and_toasts() {
        // The connection exchange carries the printer's first status, so the device page has
        // readings without waiting for a separate refresh.
        let effects = reduce(
            &ConnectionState::Connecting("aa".to_owned()),
            OpEvent::Connected {
                mac: "aa".to_owned(),
                diagnostics: diagnostics(),
            },
        );
        assert_eq!(
            effects,
            vec![
                Effect::SetConnection(ConnectionState::Connected("aa".to_owned())),
                Effect::SetModel(PrinterModel::NelkoP21),
                Effect::SetDiagnostics(Some(diagnostics())),
                Effect::RememberPrinter("aa".to_owned()),
                Effect::Notify(Toast::success("Connected.")),
            ]
        );
    }

    #[test]
    fn connect_failure_resets_to_disconnected() {
        let effects = reduce(
            &ConnectionState::Connecting("aa".to_owned()),
            OpEvent::ConnectFailed("boom".to_owned()),
        );
        assert!(matches!(
            effects[0],
            Effect::SetConnection(ConnectionState::Disconnected)
        ));
        assert!(matches!(
            effects[1],
            Effect::Notify(Toast {
                kind: ToastKind::Error,
                ..
            })
        ));
    }

    #[test]
    fn a_connection_adopts_the_model_the_printer_answered_as() {
        let d530 = Diagnostics {
            model: PrinterModel::PhomemoD530Pro,
            battery: None,
            label: None,
            paper: None,
            ..diagnostics()
        };
        let effects = reduce(
            &ConnectionState::Connecting("aa".to_owned()),
            OpEvent::Connected {
                mac: "aa".to_owned(),
                diagnostics: d530,
            },
        );
        assert!(effects.contains(&Effect::SetModel(PrinterModel::PhomemoD530Pro)));
    }

    #[test]
    fn diagnostics_applied_only_when_connected() {
        let connected = reduce(
            &ConnectionState::Connected("aa".to_owned()),
            OpEvent::Diagnostics(diagnostics()),
        );
        assert!(matches!(connected[0], Effect::SetDiagnostics(Some(_))));

        let dropped = reduce(
            &ConnectionState::Disconnected,
            OpEvent::Diagnostics(diagnostics()),
        );
        assert!(dropped.is_empty());
    }

    #[test]
    fn print_result_clears_printing_flag() {
        for event in [OpEvent::Printed, OpEvent::PrintFailed("x".to_owned())] {
            let effects = reduce(&ConnectionState::Connected("aa".to_owned()), event);
            assert!(effects
                .iter()
                .any(|e| matches!(e, Effect::SetPrinting(false))));
        }
    }

    #[test]
    fn label_rendered_carries_payload_through() {
        let effects = reduce(
            &ConnectionState::Disconnected,
            OpEvent::LabelRendered {
                generation: 7,
                preview_png: vec![1, 2, 3],
                bitmap: vec![4, 5],
            },
        );
        assert_eq!(
            effects,
            vec![Effect::SetLabel {
                generation: 7,
                preview_png: vec![1, 2, 3],
                bitmap: vec![4, 5],
            }]
        );
    }

    #[test]
    fn hit_test_returns_topmost_and_none_outside() {
        let elements = [svg(0.0, 0.0, 100.0, 50.0), svg(0.0, 0.0, 100.0, 50.0)];
        let c = Canvas::DEFAULT;
        assert_eq!(hit_test(&elements, 10.0, 10.0, c), Some(1));
        assert_eq!(hit_test(&elements, 200.0, 10.0, c), None);
        assert_eq!(hit_test(&[], 0.0, 0.0, c), None);
    }

    #[test]
    fn distance_and_midpoint() {
        assert!(close(distance((0.0, 0.0), (3.0, 4.0)), 5.0));
        let (mx, my) = midpoint((0.0, 0.0), (10.0, 20.0));
        assert!(close(mx, 5.0) && close(my, 10.0));
    }

    #[test]
    fn zoom_around_keeps_center_fixed_and_clamps() {
        // Zooming 2x about a point: that point maps to the same screen position afterward.
        let (zoom, pan) = zoom_around(1.0, (0.0, 0.0), 2.0, (100.0, 50.0));
        assert!(close(zoom, 2.0));
        // screen = pan + dot_css * zoom; for the center, (center - pan)/zoom must be unchanged.
        assert!(close((100.0 - pan.0) / zoom, 100.0));
        assert!(close((50.0 - pan.1) / zoom, 50.0));
        // Zoom clamps to the 0.5..=8.0 range.
        let (zoom, _) = zoom_around(8.0, (0.0, 0.0), 4.0, (0.0, 0.0));
        assert!(close(zoom, 8.0));
    }

    #[test]
    fn next_scan_counts_down_and_finishes_at_zero() {
        assert_eq!(next_scan(44), (43, false));
        assert_eq!(next_scan(1), (0, true));
        assert_eq!(next_scan(0), (0, true));
    }

    #[test]
    fn accept_render_only_takes_the_latest_generation() {
        // A newer edit has bumped the generation to 2: the older render (1) is dropped.
        assert!(!accept_render(1, 2));
        assert!(accept_render(2, 2));
    }

    #[test]
    fn artboard_centers_label_with_margin() {
        let (scale, off_x, off_y) = artboard(400.0, 300.0, Canvas::DEFAULT);
        // Width-constrained for a 3:1 label in a 4:3 view.
        assert!(close(scale, (400.0 - 24.0) / Canvas::DEFAULT.w));
        assert!(close(off_x, (400.0 - Canvas::DEFAULT.w * scale) / 2.0));
        assert!(close(off_y, (300.0 - Canvas::DEFAULT.h * scale) / 2.0));
        assert_eq!(artboard(0.0, 100.0, Canvas::DEFAULT), (0.0, 0.0, 0.0));
    }

    #[test]
    fn canvas_dots_round_trips_through_artboard_zoom_and_pan() {
        let (view_w, view_h) = (400.0, 300.0);
        let (scale, off_x, off_y) = artboard(view_w, view_h, Canvas::DEFAULT);
        let (zoom, pan) = (1.5, (10.0, -5.0));
        let (dx, dy) = (142.0, 48.0);
        // Forward-map the dot to a CSS point, then invert it back.
        let css_x = pan.0 + zoom * (off_x + scale * dx);
        let css_y = pan.1 + zoom * (off_y + scale * dy);
        let (rx, ry) = canvas_dots(
            (f64::from(css_x), f64::from(css_y)),
            (view_w, view_h),
            zoom,
            pan,
            Canvas::DEFAULT,
            Orientation::Deg0,
        )
        .unwrap();
        assert!(close(rx, dx) && close(ry, dy));
        assert!(
            canvas_dots((5.0, 5.0), (0.0, 100.0), 1.0, (0.0, 0.0), Canvas::DEFAULT, Orientation::Deg0)
                .is_none()
        );
    }

    #[test]
    fn canvas_dots_round_trips_under_a_rotated_view() {
        let (view_w, view_h) = (400.0, 300.0);
        let label = Canvas { w: 14.0, h: 40.0 };
        let orientation = Orientation::Deg90;
        let display = orientation.display(label);
        let (scale, off_x, off_y) = artboard(view_w, view_h, display);
        let (zoom, pan) = (1.2, (7.0, -3.0));
        let (dx, dy) = (5.0, 30.0);
        // Forward-map the label dot through the rotation, then to a CSS point, then invert.
        let (fx, fy) = (label.h - dy, dx); // Deg90 forward map
        let css_x = pan.0 + zoom * (off_x + scale * fx);
        let css_y = pan.1 + zoom * (off_y + scale * fy);
        let (rx, ry) = canvas_dots(
            (f64::from(css_x), f64::from(css_y)),
            (view_w, view_h),
            zoom,
            pan,
            label,
            orientation,
        )
        .unwrap();
        assert!(close(rx, dx) && close(ry, dy), "{rx},{ry}");
    }
}
