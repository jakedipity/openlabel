//! The label composition model and its serialization to a single label-sized SVG.
//!
//! A label is an ordered list of [`Element`]s (text and imported SVGs). Order is paint
//! order: later elements draw on top. [`compose_svg`] renders the list into one SVG sized
//! to the label, which feeds the same `openlabel_core::render_svg` pipeline used for
//! printing. The model derives `Serialize`/`Deserialize` so a design can be saved as a
//! reusable template.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// A design canvas size in millimetres, sourced from the selected print medium's physical
/// dimensions. Element geometry and [`compose_svg`] work in these physical units, so they
/// carry no printer-DPI assumption: the renderer maps the composed SVG onto whatever dot
/// resolution the target printer uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub w: f32,
    pub h: f32,
}

impl Canvas {
    /// A fixture canvas for tests and the no-medium fallback.
    pub const DEFAULT: Canvas = Canvas { w: 284.0, h: 96.0 };
}

/// The editable (printable) canvas for a `label` on this printer: the imageable area
/// clamped to the label, so elements authored against it can always be printed.
#[must_use]
pub fn editable(label: Canvas, imageable: Canvas) -> Canvas {
    Canvas {
        w: label.w.min(imageable.w),
        h: label.h.min(imageable.h),
    }
}

/// Where the `editable` canvas sits within the `label`, `(x, y)`: centered on both axes so
/// the unprintable margin is symmetric.
#[must_use]
pub fn editable_offset(label: Canvas, editable: Canvas) -> (f32, f32) {
    ((label.w - editable.w) / 2.0, (label.h - editable.h) / 2.0)
}

/// A 90° view rotation of the editor, clockwise. The design data stays in the canonical
/// (print) frame; orientation only rotates what the editor and the print preview display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orientation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl Orientation {
    /// The default for a `label`: put its longest edge along the bottom (landscape).
    #[must_use]
    pub fn longest_edge_at_bottom(label: Canvas) -> Self {
        if label.w >= label.h {
            Orientation::Deg0
        } else {
            Orientation::Deg90
        }
    }

    /// The next orientation clockwise (for the rotate control).
    #[must_use]
    pub fn cycled(self) -> Self {
        match self {
            Orientation::Deg0 => Orientation::Deg90,
            Orientation::Deg90 => Orientation::Deg180,
            Orientation::Deg180 => Orientation::Deg270,
            Orientation::Deg270 => Orientation::Deg0,
        }
    }

    /// The display bounding-box size after rotating a `label` (width/height swap at 90/270).
    #[must_use]
    pub fn display(self, label: Canvas) -> Canvas {
        match self {
            Orientation::Deg0 | Orientation::Deg180 => label,
            Orientation::Deg90 | Orientation::Deg270 => Canvas {
                w: label.h,
                h: label.w,
            },
        }
    }

    /// The SVG transform mapping `label` coordinates into the rotated display box.
    #[must_use]
    pub fn svg_transform(self, label: Canvas) -> String {
        match self {
            Orientation::Deg0 => String::new(),
            Orientation::Deg90 => format!("translate({} 0) rotate(90)", label.h),
            Orientation::Deg180 => format!("translate({} {}) rotate(180)", label.w, label.h),
            Orientation::Deg270 => format!("translate(0 {}) rotate(270)", label.w),
        }
    }

    /// Maps a point `(x, y)` in the rotated display box back to `label` coordinates (the
    /// inverse of [`svg_transform`](Self::svg_transform)).
    #[must_use]
    pub fn to_label(self, x: f32, y: f32, label: Canvas) -> (f32, f32) {
        match self {
            Orientation::Deg0 => (x, y),
            Orientation::Deg90 => (y, label.h - x),
            Orientation::Deg180 => (label.w - x, label.h - y),
            Orientation::Deg270 => (label.w - y, x),
        }
    }

    /// Maps a `canvas`-frame point `(x, y)` into this orientation's frame (the inverse of
    /// [`to_label`](Self::to_label)). Used to test a pointer against an element authored in
    /// this orientation.
    #[must_use]
    pub fn to_frame(self, x: f32, y: f32, canvas: Canvas) -> (f32, f32) {
        match self {
            Orientation::Deg0 => (x, y),
            Orientation::Deg90 => (canvas.h - y, x),
            Orientation::Deg180 => (canvas.w - x, canvas.h - y),
            Orientation::Deg270 => (y, canvas.w - x),
        }
    }

    /// The SVG transform mapping this orientation's frame back into the `canvas` frame, used
    /// to draw an element (authored in this orientation) in canvas coordinates.
    #[must_use]
    pub fn to_canvas_transform(self, canvas: Canvas) -> String {
        match self {
            Orientation::Deg0 => String::new(),
            Orientation::Deg90 => format!("translate(0 {}) rotate(270)", canvas.h),
            Orientation::Deg180 => format!("translate({} {}) rotate(180)", canvas.w, canvas.h),
            Orientation::Deg270 => format!("translate({} 0) rotate(90)", canvas.w),
        }
    }
}

/// A label's die-cut outline, drawn as the artboard shape in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Rectangle,
    Rounded,
    Circle,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Rectangle, Shape::Rounded, Shape::Circle];

    pub fn label(self) -> &'static str {
        match self {
            Shape::Rectangle => "Rectangle",
            Shape::Rounded => "Rounded",
            Shape::Circle => "Circle",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

impl HAlign {
    /// The SVG `text-anchor` value for this alignment.
    pub fn text_anchor(self) -> &'static str {
        match self {
            HAlign::Left => "start",
            HAlign::Center => "middle",
            HAlign::Right => "end",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

/// One item on the label. Coordinates are in canvas millimetres (`0..canvas.w`, `0..canvas.h`).
/// `orientation` is the view orientation the element was created in: it renders upright when
/// the view matches, and turns with the label as the view rotates away from it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Element {
    Text {
        content: String,
        x: f32,
        y: f32,
        font_size: f32,
        bold: bool,
        anchor: HAlign,
        #[serde(default)]
        orientation: Orientation,
    },
    Svg {
        name: String,
        source: String,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default)]
        orientation: Orientation,
    },
}

impl Element {
    /// A default text element centered on the canvas, sized relative to its height, upright
    /// in the `orientation` view.
    pub fn text(canvas: Canvas, orientation: Orientation) -> Self {
        let font_size = canvas.h * 0.3;
        Element::Text {
            content: "Text".to_owned(),
            x: canvas.w / 2.0,
            y: canvas.h / 2.0 + font_size * 0.35,
            font_size,
            bold: false,
            anchor: HAlign::Center,
            orientation,
        }
    }

    /// An imported SVG placed centered and scaled to fit the canvas, upright in `orientation`.
    pub fn svg(name: String, source: String, canvas: Canvas, orientation: Orientation) -> Self {
        let (intrinsic_w, intrinsic_h) = intrinsic_size(&source);
        let ratio = if intrinsic_h > 0.0 {
            intrinsic_w / intrinsic_h
        } else {
            1.0
        };
        let mut width = canvas.w * 0.9;
        let mut height = width / ratio;
        if height > canvas.h * 0.66 {
            height = canvas.h * 0.66;
            width = height * ratio;
        }
        Element::Svg {
            name,
            source,
            x: (canvas.w - width) / 2.0,
            y: (canvas.h - height) / 2.0,
            width,
            height,
            orientation,
        }
    }

    /// The element's own orientation: the geometry it stores is authored upright in this
    /// orientation's frame, and rendered into the canvas frame via
    /// [`Orientation::to_canvas_transform`].
    pub fn orientation(&self) -> Orientation {
        match self {
            Element::Text { orientation, .. } | Element::Svg { orientation, .. } => *orientation,
        }
    }

    /// A short label for the element list.
    pub fn summary(&self) -> String {
        match self {
            Element::Text { content, .. } => {
                if content.is_empty() {
                    "(empty text)".to_owned()
                } else {
                    content.clone()
                }
            }
            Element::Svg { name, .. } => name.clone(),
        }
    }

    pub fn nudge(&mut self, dx: f32, dy: f32, canvas: Canvas) {
        let (bx, by, bw, bh) = self.bbox();
        let (x, y) = self.position_mut();
        // The bounding box sits at a fixed offset from the stored anchor; clamp the anchor so
        // the whole box stays on the canvas, not just its origin.
        let off_x = bx - *x;
        let off_y = by - *y;
        let max_x = (canvas.w - bw - off_x).max(-off_x);
        let max_y = (canvas.h - bh - off_y).max(-off_y);
        *x = (*x + dx).clamp(-off_x, max_x);
        *y = (*y + dy).clamp(-off_y, max_y);
    }

    fn position_mut(&mut self) -> (&mut f32, &mut f32) {
        match self {
            Element::Text { x, y, .. } | Element::Svg { x, y, .. } => (x, y),
        }
    }

    pub fn align_h(&mut self, align: HAlign, canvas: Canvas) {
        let margin = canvas.w * 0.05;
        match self {
            Element::Text { x, anchor, .. } => {
                *anchor = align;
                *x = match align {
                    HAlign::Left => margin,
                    HAlign::Center => canvas.w / 2.0,
                    HAlign::Right => canvas.w - margin,
                };
            }
            Element::Svg { x, width, .. } => {
                *x = match align {
                    HAlign::Left => 0.0,
                    HAlign::Center => (canvas.w - *width) / 2.0,
                    HAlign::Right => canvas.w - *width,
                };
            }
        }
    }

    pub fn align_v(&mut self, align: VAlign, canvas: Canvas) {
        let margin = canvas.h * 0.05;
        match self {
            Element::Text { y, font_size, .. } => {
                *y = match align {
                    VAlign::Top => *font_size,
                    VAlign::Middle => canvas.h / 2.0 + *font_size * 0.35,
                    VAlign::Bottom => canvas.h - margin,
                };
            }
            Element::Svg { y, height, .. } => {
                *y = match align {
                    VAlign::Top => 0.0,
                    VAlign::Middle => (canvas.h - *height) / 2.0,
                    VAlign::Bottom => canvas.h - *height,
                };
            }
        }
    }

    /// Sets the visual size: font size for text, or height (width follows aspect) for SVGs.
    pub fn set_scale(&mut self, value: f32, canvas: Canvas) {
        match self {
            Element::Text { font_size, .. } => *font_size = value.clamp(1.0, canvas.h),
            Element::Svg { width, height, .. } => {
                let ratio = if *height > 0.0 { *width / *height } else { 1.0 };
                *height = value.clamp(6.0, canvas.h);
                *width = (*height * ratio).clamp(6.0, canvas.w);
            }
        }
    }

    /// The current scale value: font size for text, height for SVGs.
    pub fn scale(&self) -> f32 {
        match self {
            Element::Text { font_size, .. } => *font_size,
            Element::Svg { height, .. } => *height,
        }
    }

    /// Approximate bounding box `(x, y, width, height)` in canvas dots, for hit-testing
    /// and drawing the drag handle. Text is estimated from a nominal glyph advance since
    /// the exact rasterized width isn't known here.
    #[allow(clippy::cast_precision_loss)]
    pub fn bbox(&self) -> (f32, f32, f32, f32) {
        match self {
            Element::Svg {
                x,
                y,
                width,
                height,
                ..
            } => (*x, *y, *width, *height),
            Element::Text {
                content,
                x,
                y,
                font_size,
                anchor,
                ..
            } => {
                let glyphs = content.chars().count().max(1) as f32;
                let width = glyphs * font_size * 0.6;
                let left = match anchor {
                    HAlign::Left => *x,
                    HAlign::Center => *x - width / 2.0,
                    HAlign::Right => *x - width,
                };
                (left, *y - *font_size, width, *font_size * 1.2)
            }
        }
    }

    /// Whether canvas point `(px, py)` falls within this element's bounding box.
    pub fn contains(&self, px: f32, py: f32) -> bool {
        let (x, y, w, h) = self.bbox();
        px >= x && px <= x + w && py >= y && py <= y + h
    }

    /// Scales the element to fill the canvas (minus a small margin), preserving aspect for
    /// SVGs, and centers it.
    #[allow(clippy::cast_precision_loss)]
    pub fn fit_to_label(&mut self, canvas: Canvas) {
        // Margin is a small fraction of the canvas so it scales with the medium size.
        let margin = canvas.w.min(canvas.h) * 0.05;
        let max_w = (canvas.w - 2.0 * margin).max(0.0);
        let max_h = (canvas.h - 2.0 * margin).max(0.0);
        match self {
            Element::Svg {
                x,
                y,
                width,
                height,
                ..
            } => {
                let ratio = if *height > 0.0 { *width / *height } else { 1.0 };
                let mut w = max_w;
                let mut h = w / ratio;
                if h > max_h {
                    h = max_h;
                    w = h * ratio;
                }
                *width = w;
                *height = h;
                *x = (canvas.w - w) / 2.0;
                *y = (canvas.h - h) / 2.0;
            }
            Element::Text {
                content,
                x,
                y,
                font_size,
                anchor,
                ..
            } => {
                let glyphs = content.chars().count().max(1) as f32;
                // Approximate: glyph advance ~0.6 em, so this font size fills the width.
                let by_width = max_w / (glyphs * 0.6);
                *font_size = by_width.min(max_h).max(1.0);
                *anchor = HAlign::Center;
                *x = canvas.w / 2.0;
                *y = canvas.h / 2.0 + *font_size * 0.35;
            }
        }
    }

    /// A cheap snapshot of the fields the Edit controls need, so the editor doesn't clone
    /// the whole element (including a potentially large SVG `source`) on every re-render.
    pub fn edit_info(&self) -> EditInfo {
        let scale = self.scale();
        match self {
            Element::Text { content, bold, .. } => EditInfo {
                is_text: true,
                text: content.clone(),
                bold: *bold,
                scale,
                name: String::new(),
            },
            Element::Svg { name, .. } => EditInfo {
                is_text: false,
                text: String::new(),
                bold: false,
                scale,
                name: name.clone(),
            },
        }
    }
}

/// The selected element's editable fields, without its (possibly large) SVG source.
#[derive(Clone, PartialEq)]
pub struct EditInfo {
    pub is_text: bool,
    pub text: String,
    pub bold: bool,
    pub scale: f32,
    pub name: String,
}

/// Renders an ordered element list into an SVG document sized to the editable `canvas`, which
/// maps 1:1 to the print head. Each element is authored in its own orientation's frame and
/// transformed into the canvas frame here.
pub fn compose_svg(elements: &[Element], canvas: Canvas) -> String {
    let (w, h) = (canvas.w, canvas.h);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
         viewBox=\"0 0 {w} {h}\">"
    );
    svg.push_str("<rect width=\"100%\" height=\"100%\" fill=\"white\"/>");
    write_elements(&mut svg, elements, canvas);
    svg.push_str("</svg>");
    svg
}

/// Renders the design as the editor shows it at `orientation`: the canvas frame wrapped in
/// the view rotation, so previews match the editor and the printed label held that way. The
/// print raster instead uses [`compose_svg`] (the fixed print-head frame).
pub fn preview_svg(elements: &[Element], editable: Canvas, orientation: Orientation) -> String {
    let view = orientation.display(editable);
    let (w, h) = (view.w, view.h);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
         viewBox=\"0 0 {w} {h}\">"
    );
    let _ = write!(svg, "<g transform=\"{}\">", orientation.svg_transform(editable));
    let _ = write!(
        svg,
        "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"white\"/>",
        editable.w, editable.h
    );
    write_elements(&mut svg, elements, editable);
    svg.push_str("</g></svg>");
    svg
}

/// Writes each element into `svg`, mapping it from its own orientation's frame into `canvas`.
fn write_elements(svg: &mut String, elements: &[Element], canvas: Canvas) {
    for element in elements {
        let transform = element.orientation().to_canvas_transform(canvas);
        if !transform.is_empty() {
            let _ = write!(svg, "<g transform=\"{transform}\">");
        }
        match element {
            Element::Text {
                content,
                x,
                y,
                font_size,
                bold,
                anchor,
                ..
            } => {
                let weight = if *bold { "bold" } else { "normal" };
                let _ = write!(
                    svg,
                    "<text x=\"{x}\" y=\"{y}\" font-size=\"{font_size}\" font-weight=\"{weight}\" \
                     text-anchor=\"{}\" fill=\"black\">{}</text>",
                    anchor.text_anchor(),
                    escape_xml(content),
                );
            }
            Element::Svg {
                source,
                x,
                y,
                width,
                height,
                ..
            } => {
                let (view_box, inner) = svg_body(source);
                let _ = write!(
                    svg,
                    "<svg x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" \
                     viewBox=\"{view_box}\" preserveAspectRatio=\"xMidYMid meet\" \
                     overflow=\"hidden\">{inner}</svg>"
                );
            }
        }
        if !transform.is_empty() {
            svg.push_str("</g>");
        }
    }
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Extracts an imported SVG's `viewBox` and inner markup so it can be nested inside the
/// composed document. Falls back to a unit box when the source can't be parsed.
///
/// Imported SVGs are trusted: they are files the user picks from their own device and
/// prints to their own printer, and the renderer (resvg/usvg) neither executes scripts
/// nor fetches remote references. If designs/SVGs ever become importable from untrusted
/// sources, sanitize scripts, external references, and embedded resources here (and parse
/// with a real XML parser rather than this string extraction).
fn svg_body(source: &str) -> (String, String) {
    let Some(open_start) = source.find("<svg") else {
        return ("0 0 100 100".to_owned(), String::new());
    };
    let Some(open_end) = source[open_start..].find('>').map(|i| open_start + i) else {
        return ("0 0 100 100".to_owned(), String::new());
    };
    let attrs = &source[open_start + 4..open_end];
    let inner = source[open_end + 1..]
        .rfind("</svg>")
        .map_or("", |close| &source[open_end + 1..open_end + 1 + close]);

    let view_box = attribute(attrs, "viewBox").map_or_else(
        || {
            let (w, h) = intrinsic_size(source);
            format!("0 0 {w} {h}")
        },
        str::to_owned,
    );
    (view_box, inner.to_owned())
}

/// The imported SVG's intrinsic size, from `viewBox` or `width`/`height`, defaulting square.
fn intrinsic_size(source: &str) -> (f32, f32) {
    let open = source.find("<svg").and_then(|start| {
        source[start..]
            .find('>')
            .map(|i| &source[start + 4..start + i])
    });
    let Some(attrs) = open else {
        return (100.0, 100.0);
    };
    if let Some(view_box) = attribute(attrs, "viewBox") {
        let parts: Vec<f32> = view_box
            .split_whitespace()
            .filter_map(|value| value.parse().ok())
            .collect();
        if let [_, _, w, h] = parts[..] {
            if w > 0.0 && h > 0.0 {
                return (w, h);
            }
        }
    }
    let width = attribute(attrs, "width").and_then(parse_length);
    let height = attribute(attrs, "height").and_then(parse_length);
    match (width, height) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => (w, h),
        _ => (100.0, 100.0),
    }
}

fn parse_length(value: &str) -> Option<f32> {
    let digits: String = value
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits.parse().ok()
}

/// Reads the value of an `name="..."` or `name='...'` attribute from a tag's attribute
/// string. Not a full XML parser: it handles the quoting real-world SVGs use, not the
/// entire grammar.
fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let key = format!("{name}={quote}");
        if let Some(found) = attrs.find(&key) {
            let start = found + key.len();
            if let Some(end) = attrs[start..].find(quote) {
                return Some(&attrs[start..start + end]);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Canvas = Canvas::DEFAULT;

    #[test]
    fn compose_wraps_elements_in_a_label_sized_document() {
        let svg = compose_svg(&[], C);
        assert!(svg.contains("width=\"284\" height=\"96\""));
        assert!(svg.contains("viewBox=\"0 0 284 96\""));
        assert!(svg.contains("fill=\"white\""));
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn orientation_to_label_inverts_the_rotation() {
        let label = Canvas { w: 14.0, h: 40.0 };
        let (x, y) = (3.0, 30.0);
        // Forward map (label -> display box) per orientation, then invert back.
        let cases = [
            (Orientation::Deg0, (x, y)),
            (Orientation::Deg90, (label.h - y, x)),
            (Orientation::Deg180, (label.w - x, label.h - y)),
            (Orientation::Deg270, (y, label.w - x)),
        ];
        for (orientation, (dispx, dispy)) in cases {
            let (lx, ly) = orientation.to_label(dispx, dispy, label);
            assert!((lx - x).abs() < 1e-4 && (ly - y).abs() < 1e-4, "{orientation:?}");
        }
        assert_eq!(Orientation::Deg90.display(label), Canvas { w: 40.0, h: 14.0 });
        assert_eq!(Orientation::longest_edge_at_bottom(label), Orientation::Deg90);
    }

    #[test]
    fn editable_is_the_imageable_area_clamped_to_the_label() {
        // Oversized label: the head's imageable area limits it.
        let e = editable(Canvas { w: 14.0, h: 40.0 }, Canvas { w: 12.0, h: 35.5 });
        assert_eq!(e, Canvas { w: 12.0, h: 35.5 });
        // The editable is centered within the label, so the margin is symmetric.
        let (ox, oy) = editable_offset(Canvas { w: 14.0, h: 40.0 }, e);
        assert!((ox - 1.0).abs() < f32::EPSILON);
        assert!((oy - 2.25).abs() < f32::EPSILON);
    }

    #[test]
    fn text_element_emits_escaped_content_and_anchor() {
        let element = Element::Text {
            content: "A & B <label>".to_owned(),
            x: 10.0,
            y: 20.0,
            font_size: 24.0,
            bold: true,
            anchor: HAlign::Left,
            orientation: Orientation::Deg0,
        };
        let svg = compose_svg(std::slice::from_ref(&element), C);
        assert!(svg.contains("A &amp; B &lt;label&gt;"));
        assert!(svg.contains("text-anchor=\"start\""));
        assert!(svg.contains("font-weight=\"bold\""));
    }

    #[test]
    fn imported_svg_is_nested_with_its_view_box() {
        let source = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 50 20"><circle cx="10" cy="10" r="5"/></svg>"#;
        let element = Element::svg("logo.svg".to_owned(), source.to_owned(), C, Orientation::Deg0);
        let svg = compose_svg(std::slice::from_ref(&element), C);
        assert!(svg.contains("viewBox=\"0 0 50 20\""));
        assert!(svg.contains("<circle cx=\"10\" cy=\"10\" r=\"5\"/>"));
        assert!(svg.contains("preserveAspectRatio=\"xMidYMid meet\""));
    }

    #[test]
    fn imported_svg_default_size_preserves_aspect_ratio() {
        let source = r#"<svg viewBox="0 0 100 25"></svg>"#;
        let Element::Svg { width, height, .. } =
            Element::svg("wide.svg".to_owned(), source.to_owned(), C, Orientation::Deg0)
        else {
            panic!("expected svg element");
        };
        // Aspect preserved (4:1) and the element fits within the canvas.
        assert!((width / height - 4.0).abs() < 0.01);
        assert!(width <= C.w && height <= C.h);
    }

    #[test]
    fn horizontal_align_sets_svg_x_by_width() {
        let mut element = Element::Svg {
            name: "l".to_owned(),
            source: r#"<svg viewBox="0 0 10 10"></svg>"#.to_owned(),
            x: 0.0,
            y: 0.0,
            width: 84.0,
            height: 20.0,
            orientation: Orientation::Deg0,
        };
        element.align_h(HAlign::Right, C);
        if let Element::Svg { x, .. } = element {
            assert!((x - 200.0).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn composed_design_rasterizes_through_the_core() {
        let svg_src =
            r#"<svg viewBox="0 0 40 40"><rect width="40" height="40" fill="black"/></svg>"#;
        let elements = vec![
            Element::Text {
                content: "HELLO".to_owned(),
                x: 142.0,
                y: 54.0,
                font_size: 24.0,
                bold: false,
                anchor: HAlign::Center,
                orientation: Orientation::Deg0,
            },
            Element::svg("box".to_owned(), svg_src.to_owned(), C, Orientation::Deg0),
        ];
        let svg = compose_svg(&elements, C);
        for model in [
            openlabel_core::PrinterModel::NelkoP21,
            openlabel_core::PrinterModel::PhomemoD530Pro,
        ] {
            let target = model.target_for((C.w, C.h));
            let label =
                openlabel_core::render_svg(&svg, target, None).expect("composed design renders");
            assert_eq!(label.bitmap.len(), target.len());
            assert!(
                label.bitmap.iter().any(|byte| *byte != 0xff),
                "expected ink for {model:?}"
            );
        }
    }

    #[test]
    fn nudge_keeps_the_whole_bbox_on_canvas() {
        for mut element in [Element::text(C, Orientation::Deg0), svg_element(120.0, 60.0)] {
            for (dx, dy) in [(-1000.0, -1000.0), (1000.0, 1000.0)] {
                element.nudge(dx, dy, C);
                let (x, y, w, h) = element.bbox();
                assert!(x >= -0.01, "left edge off canvas: {x}");
                assert!(y >= -0.01, "top edge off canvas: {y}");
                assert!(x + w <= C.w + 0.01, "right edge off canvas: {}", x + w);
                assert!(y + h <= C.h + 0.01, "bottom edge off canvas: {}", y + h);
            }
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    fn svg_element(width: f32, height: f32) -> Element {
        Element::Svg {
            name: "e".to_owned(),
            source: r#"<svg viewBox="0 0 10 10"></svg>"#.to_owned(),
            x: 20.0,
            y: 10.0,
            width,
            height,
            orientation: Orientation::Deg0,
        }
    }

    #[test]
    fn svg_bbox_is_exact_and_hit_tested() {
        let element = svg_element(60.0, 40.0);
        let (x, y, w, h) = element.bbox();
        assert!(close(x, 20.0) && close(y, 10.0) && close(w, 60.0) && close(h, 40.0));
        // Inside, on the edge, and outside.
        assert!(element.contains(25.0, 15.0));
        assert!(element.contains(20.0, 10.0));
        assert!(!element.contains(19.0, 15.0));
        assert!(!element.contains(25.0, 60.0));
    }

    #[test]
    fn text_bbox_accounts_for_anchor_and_baseline() {
        let element = Element::Text {
            content: "AAAA".to_owned(),
            x: 100.0,
            y: 50.0,
            font_size: 20.0,
            bold: false,
            anchor: HAlign::Center,
            orientation: Orientation::Deg0,
        };
        let (x, y, w, h) = element.bbox();
        // width ≈ 4 glyphs * 20 * 0.6 = 48; centered → left = 100 - 24.
        assert!(close(w, 48.0));
        assert!(close(x, 76.0));
        // top = baseline - font_size; height = 1.2 * font_size.
        assert!(close(y, 30.0));
        assert!(close(h, 24.0));
        assert!(element.contains(100.0, 40.0));
    }

    #[test]
    fn align_h_sets_text_anchor_and_x() {
        let mut element = Element::text(C, Orientation::Deg0);
        element.align_h(HAlign::Left, C);
        let Element::Text { x, anchor, .. } = &element else {
            panic!("expected text");
        };
        assert_eq!(*anchor, HAlign::Left);
        assert!(close(*x, C.w * 0.05));

        element.align_h(HAlign::Right, C);
        if let Element::Text { x, anchor, .. } = &element {
            assert_eq!(*anchor, HAlign::Right);
            assert!(close(*x, C.w - C.w * 0.05));
        }
    }

    #[test]
    fn align_v_positions_text_and_svg() {
        let mut text = Element::Text {
            content: "x".to_owned(),
            x: 0.0,
            y: 0.0,
            font_size: 20.0,
            bold: false,
            anchor: HAlign::Left,
            orientation: Orientation::Deg0,
        };
        text.align_v(VAlign::Top, C);
        assert!(close(y_of(&text), 20.0));
        text.align_v(VAlign::Bottom, C);
        assert!(close(y_of(&text), C.h - C.h * 0.05));

        let mut svg = svg_element(40.0, 30.0);
        svg.align_v(VAlign::Top, C);
        assert!(close(y_of(&svg), 0.0));
        svg.align_v(VAlign::Middle, C);
        assert!(close(y_of(&svg), (C.h - 30.0) / 2.0));
    }

    fn y_of(element: &Element) -> f32 {
        match element {
            Element::Text { y, .. } | Element::Svg { y, .. } => *y,
        }
    }

    #[test]
    fn set_scale_clamps_text_and_preserves_svg_aspect() {
        let mut text = Element::text(C, Orientation::Deg0);
        text.set_scale(200.0, C);
        assert!(close(text.scale(), C.h)); // clamped to canvas height

        let mut svg = svg_element(100.0, 50.0); // ratio 2:1
        svg.set_scale(20.0, C);
        if let Element::Svg { width, height, .. } = svg {
            assert!(close(height, 20.0));
            assert!(close(width, 40.0)); // aspect preserved
        }
    }

    #[test]
    fn intrinsic_size_falls_back_to_width_height_then_default() {
        assert_eq!(
            intrinsic_size(r#"<svg width="120px" height="30"></svg>"#),
            (120.0, 30.0)
        );
        assert_eq!(intrinsic_size("no svg here"), (100.0, 100.0));
        assert_eq!(intrinsic_size("<svg></svg>"), (100.0, 100.0));
    }

    #[test]
    fn attribute_parsing_handles_single_quotes() {
        assert_eq!(
            intrinsic_size(r"<svg viewBox='0 0 40 20'></svg>"),
            (40.0, 20.0)
        );
        let (view_box, _) = svg_body(r"<svg viewBox='0 0 40 20'><rect/></svg>");
        assert_eq!(view_box, "0 0 40 20");
    }

    #[test]
    fn svg_body_handles_missing_root_and_missing_close() {
        let (view_box, inner) = svg_body("not svg at all");
        assert_eq!(view_box, "0 0 100 100");
        assert!(inner.is_empty());

        // Open tag with a viewBox but no closing tag: view box parsed, inner empty.
        let (view_box, inner) = svg_body(r#"<svg viewBox="0 0 8 8"><rect/>"#);
        assert_eq!(view_box, "0 0 8 8");
        assert!(inner.is_empty());
    }
}
