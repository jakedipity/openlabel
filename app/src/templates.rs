//! Saved label designs, persisted as JSON files under the app's data directory.
//!
//! Each template is stored as `{id}.json`, where `id` is an opaque generated identifier
//! ([`new_id`]); the display name lives inside the file, so renaming never moves the file and
//! names need not be unique. [`load`] converts the frozen file schema to a [`Template`];
//! callers only see current types. Frozen schemas and conversions live in [`stored`].

use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use base64::Engine;
use jiff::{Timestamp, Unit, Zoned};
use openlabel_core::PrinterModel;
use uuid::Uuid;

use crate::editor::{self, Canvas, Element, Orientation, Shape};
use crate::platform;

/// A loaded template: its display name, design canvas, gap, shape, view orientation, and
/// elements.
#[derive(Debug)]
pub struct Template {
    pub name: String,
    pub canvas: Canvas,
    pub gap_mm: f32,
    pub shape: Shape,
    pub orientation: Orientation,
    pub elements: Vec<Element>,
}

/// Generates a fresh, opaque template identifier used as its file name.
#[must_use]
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn invalid_data(error: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

/// Frozen saved-file schema and its conversions to the current [`crate::editor::Element`].
mod stored {
    use std::borrow::Cow;

    use serde::{Deserialize, Serialize};

    use crate::editor::{Element, HAlign, Orientation, Shape};

    /// The saved-file version written by [`super::save`].
    pub const VERSION: u32 = 1;

    /// A saved file: a version, the display name, the design geometry, and its elements in the
    /// frozen schema.
    #[derive(Serialize, Deserialize)]
    pub struct File<'a> {
        pub version: u32,
        #[serde(borrow)]
        pub name: Cow<'a, str>,
        pub width_mm: f32,
        pub height_mm: f32,
        #[serde(default)]
        pub gap_mm: f32,
        pub shape: v1::Shape,
        #[serde(default)]
        pub orientation: v1::Orientation,
        #[serde(borrow)]
        pub elements: Vec<v1::Element<'a>>,
    }

    /// Frozen element schema, version 1. Strings borrow from the input via `Cow`.
    pub mod v1 {
        use super::{Cow, Deserialize, Serialize};

        #[derive(Serialize, Deserialize, Clone, Copy, Default)]
        pub enum Orientation {
            #[default]
            Deg0,
            Deg90,
            Deg180,
            Deg270,
        }

        #[derive(Serialize, Deserialize, Clone, Copy)]
        pub enum Shape {
            Rectangle,
            Rounded,
            Circle,
        }

        #[derive(Serialize, Deserialize, Clone, Copy)]
        pub enum HAlign {
            Left,
            Center,
            Right,
        }

        #[derive(Serialize, Deserialize)]
        pub enum Element<'a> {
            Text {
                content: Cow<'a, str>,
                x: f32,
                y: f32,
                font_size: f32,
                bold: bool,
                anchor: HAlign,
                #[serde(default)]
                orientation: Orientation,
            },
            Svg {
                name: Cow<'a, str>,
                source: Cow<'a, str>,
                x: f32,
                y: f32,
                width: f32,
                height: f32,
                #[serde(default)]
                orientation: Orientation,
            },
        }
    }

    impl From<Orientation> for v1::Orientation {
        fn from(value: Orientation) -> Self {
            match value {
                Orientation::Deg0 => v1::Orientation::Deg0,
                Orientation::Deg90 => v1::Orientation::Deg90,
                Orientation::Deg180 => v1::Orientation::Deg180,
                Orientation::Deg270 => v1::Orientation::Deg270,
            }
        }
    }

    impl From<v1::Orientation> for Orientation {
        fn from(value: v1::Orientation) -> Self {
            match value {
                v1::Orientation::Deg0 => Orientation::Deg0,
                v1::Orientation::Deg90 => Orientation::Deg90,
                v1::Orientation::Deg180 => Orientation::Deg180,
                v1::Orientation::Deg270 => Orientation::Deg270,
            }
        }
    }

    impl From<Shape> for v1::Shape {
        fn from(value: Shape) -> Self {
            match value {
                Shape::Rectangle => v1::Shape::Rectangle,
                Shape::Rounded => v1::Shape::Rounded,
                Shape::Circle => v1::Shape::Circle,
            }
        }
    }

    impl From<v1::Shape> for Shape {
        fn from(value: v1::Shape) -> Self {
            match value {
                v1::Shape::Rectangle => Shape::Rectangle,
                v1::Shape::Rounded => Shape::Rounded,
                v1::Shape::Circle => Shape::Circle,
            }
        }
    }

    impl From<HAlign> for v1::HAlign {
        fn from(value: HAlign) -> Self {
            match value {
                HAlign::Left => v1::HAlign::Left,
                HAlign::Center => v1::HAlign::Center,
                HAlign::Right => v1::HAlign::Right,
            }
        }
    }

    impl From<v1::HAlign> for HAlign {
        fn from(value: v1::HAlign) -> Self {
            match value {
                v1::HAlign::Left => HAlign::Left,
                v1::HAlign::Center => HAlign::Center,
                v1::HAlign::Right => HAlign::Right,
            }
        }
    }

    impl<'a> From<&'a Element> for v1::Element<'a> {
        fn from(element: &'a Element) -> Self {
            match element {
                Element::Text {
                    content,
                    x,
                    y,
                    font_size,
                    bold,
                    anchor,
                    orientation,
                } => v1::Element::Text {
                    content: Cow::Borrowed(content),
                    x: *x,
                    y: *y,
                    font_size: *font_size,
                    bold: *bold,
                    anchor: (*anchor).into(),
                    orientation: (*orientation).into(),
                },
                Element::Svg {
                    name,
                    source,
                    x,
                    y,
                    width,
                    height,
                    orientation,
                } => v1::Element::Svg {
                    name: Cow::Borrowed(name),
                    source: Cow::Borrowed(source),
                    x: *x,
                    y: *y,
                    width: *width,
                    height: *height,
                    orientation: (*orientation).into(),
                },
            }
        }
    }

    impl From<v1::Element<'_>> for Element {
        fn from(element: v1::Element<'_>) -> Self {
            match element {
                v1::Element::Text {
                    content,
                    x,
                    y,
                    font_size,
                    bold,
                    anchor,
                    orientation,
                } => Element::Text {
                    content: content.into_owned(),
                    x,
                    y,
                    font_size,
                    bold,
                    anchor: anchor.into(),
                    orientation: orientation.into(),
                },
                v1::Element::Svg {
                    name,
                    source,
                    x,
                    y,
                    width,
                    height,
                    orientation,
                } => Element::Svg {
                    name: name.into_owned(),
                    source: source.into_owned(),
                    x,
                    y,
                    width,
                    height,
                    orientation: orientation.into(),
                },
            }
        }
    }
}

/// A saved template's id and display name plus a self-contained SVG thumbnail (a data URI)
/// for previewing it on the Templates tab without rasterizing through the core renderer.
#[derive(Clone, PartialEq)]
pub struct TemplateEntry {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
}

/// A saved template's metadata, for the detail view: its design geometry, gap, and creation
/// instant (the file's birth time, or its modified time where the file system records no birth
/// time). Format the instant for display with [`created_label`].
#[derive(Clone, PartialEq)]
pub struct TemplateInfo {
    pub width_mm: f32,
    pub height_mm: f32,
    pub gap_mm: f32,
    pub shape: Shape,
    pub created: SystemTime,
}

/// A creation instant formatted for display by [`created_label`]. Within the last two weeks
/// it's a relative phrase that reveals the absolute date when tapped ([`Created::Recent`]);
/// older than that (or when the instant is out of range) it's just the absolute date
/// ([`Created::Absolute`]).
#[derive(Clone, PartialEq, Debug)]
pub enum Created {
    Recent { relative: String, absolute: String },
    Absolute(String),
}

fn dir() -> PathBuf {
    platform::cache_base().join("templates")
}

fn path_for(id: &str) -> PathBuf {
    dir().join(format!("{id}.json"))
}

/// Returns saved template ids, sorted.
pub fn list() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::to_owned)
            } else {
                None
            }
        })
        .collect();
    ids.sort();
    ids
}

/// Loads every saved template and renders each to a thumbnail data URI, sorted by id.
/// Templates that fail to load are skipped.
pub fn entries(model: PrinterModel) -> Vec<TemplateEntry> {
    list()
        .into_iter()
        .filter_map(|id| {
            let template = load(&id).ok()?;
            let editable = editor::editable(template.canvas, crate::medium::imageable(model));
            let svg = editor::preview_svg(&template.elements, editable, template.orientation);
            let thumbnail = format!(
                "data:image/svg+xml;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(svg)
            );
            Some(TemplateEntry {
                id,
                name: template.name,
                thumbnail,
            })
        })
        .collect()
}

/// Loads the metadata for the template `id`: its geometry from the file contents, and its
/// creation instant from the file system (its birth time, or its modified time where none is
/// recorded).
pub fn info(id: &str) -> io::Result<TemplateInfo> {
    let template = load(id)?;
    let metadata = std::fs::metadata(path_for(id))?;
    let created = metadata.created().or_else(|_| metadata.modified())?;
    Ok(TemplateInfo {
        width_mm: template.canvas.w,
        height_mm: template.canvas.h,
        gap_mm: template.gap_mm,
        shape: template.shape,
        created,
    })
}

/// Formats the creation instant `time` for display relative to the current moment.
#[must_use]
pub fn created_label(time: SystemTime) -> Created {
    created_display(time, &Zoned::now())
}

/// Renders `time` in the timezone of `now`: a relative phrase (`"today"`, `"yesterday"`,
/// `"N days ago"`) when it falls within the last two weeks, otherwise the absolute date.
/// Falls back to `"unknown"` if `time` is out of the representable range.
fn created_display(time: SystemTime, now: &Zoned) -> Created {
    let Ok(timestamp) = Timestamp::try_from(time) else {
        return Created::Absolute("unknown".to_owned());
    };
    let date = timestamp.to_zoned(now.time_zone().clone()).date();
    let absolute = date.strftime("%b %-d %Y").to_string();
    let Ok(span) = date.until((Unit::Day, now.date())) else {
        return Created::Absolute(absolute);
    };
    let relative = match span.get_days() {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        days @ 2..=13 => format!("{days} days ago"),
        _ => return Created::Absolute(absolute),
    };
    Created::Recent { relative, absolute }
}

/// Saves a design (`name`, `canvas`, `gap_mm`, `shape`, `elements`) to the template `id`,
/// creating or overwriting `{id}.json`.
pub fn save(
    id: &str,
    name: &str,
    canvas: Canvas,
    gap_mm: f32,
    shape: Shape,
    orientation: Orientation,
    elements: &[Element],
) -> io::Result<()> {
    std::fs::create_dir_all(dir())?;
    let file = stored::File {
        version: stored::VERSION,
        name: std::borrow::Cow::Borrowed(name),
        width_mm: canvas.w,
        height_mm: canvas.h,
        gap_mm,
        shape: shape.into(),
        orientation: orientation.into(),
        elements: elements.iter().map(stored::v1::Element::from).collect(),
    };
    let json = serde_json::to_string_pretty(&file).map_err(invalid_data)?;
    std::fs::write(path_for(id), json)?;
    Ok(())
}

/// Loads the template `id`, converting its stored geometry and elements to the current types.
/// An unknown file version or malformed contents is an error.
pub fn load(id: &str) -> io::Result<Template> {
    let json = std::fs::read_to_string(path_for(id))?;
    let file: stored::File = serde_json::from_str(&json).map_err(invalid_data)?;
    if file.version != stored::VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported template version {}", file.version),
        ));
    }
    Ok(Template {
        name: file.name.into_owned(),
        canvas: Canvas {
            w: file.width_mm,
            h: file.height_mm,
        },
        gap_mm: file.gap_mm,
        shape: file.shape.into(),
        orientation: file.orientation.into(),
        elements: file.elements.into_iter().map(Element::from).collect(),
    })
}

/// Renames the template `id` to `new_name`, rewriting the same file in place.
pub fn rename(id: &str, new_name: &str) -> io::Result<()> {
    let template = load(id)?;
    save(
        id,
        new_name,
        template.canvas,
        template.gap_mm,
        template.shape,
        template.orientation,
        &template.elements,
    )
}

/// Deletes the template `id`, if it exists.
pub fn delete(id: &str) -> io::Result<()> {
    match std::fs::remove_file(path_for(id)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Canvas, Element, HAlign, Orientation, Shape};

    fn sample() -> Vec<Element> {
        vec![
            Element::Text {
                content: "Hi".to_owned(),
                x: 1.0,
                y: 2.0,
                font_size: 12.0,
                bold: true,
                anchor: HAlign::Center,
                orientation: Orientation::Deg0,
            },
            Element::Svg {
                name: "logo.svg".to_owned(),
                source: r#"<svg viewBox="0 0 10 10"></svg>"#.to_owned(),
                x: 3.0,
                y: 4.0,
                width: 20.0,
                height: 10.0,
                orientation: Orientation::Deg0,
            },
        ]
    }

    const CANVAS: Canvas = Canvas { w: 40.0, h: 30.0 };

    #[test]
    fn save_load_delete_round_trip() {
        let id = "openlabel-test-roundtrip";
        let elements = sample();

        save(id, "My Label", CANVAS, 3.0, Shape::Rounded, Orientation::Deg90, &elements)
            .expect("save");
        assert!(list().contains(&id.to_owned()));

        let loaded = load(id).expect("load");
        assert_eq!(loaded.name, "My Label");
        assert_eq!(loaded.elements, elements);
        assert_eq!(loaded.canvas, CANVAS);
        assert!((loaded.gap_mm - 3.0).abs() < f32::EPSILON);
        assert_eq!(loaded.shape, Shape::Rounded);
        assert_eq!(loaded.orientation, Orientation::Deg90);

        delete(id).expect("delete");
        assert!(!list().contains(&id.to_owned()));
    }

    #[test]
    fn rename_keeps_the_same_id_and_design() {
        let id = "openlabel-test-rename";
        let elements = sample();
        save(id, "Before", CANVAS, 3.0, Shape::Circle, Orientation::Deg0, &elements).expect("save");

        rename(id, "After").expect("rename");
        let loaded = load(id).expect("load");
        assert_eq!(loaded.name, "After");
        assert_eq!(loaded.elements, elements);

        delete(id).ok();
    }

    fn file_of(elements: &[Element]) -> stored::File<'_> {
        stored::File {
            version: stored::VERSION,
            name: std::borrow::Cow::Borrowed("My Label"),
            width_mm: CANVAS.w,
            height_mm: CANVAS.h,
            gap_mm: 3.0,
            shape: Shape::Circle.into(),
            orientation: Orientation::Deg0.into(),
            elements: elements.iter().map(stored::v1::Element::from).collect(),
        }
    }

    #[test]
    fn saved_file_records_version_name_geometry_and_elements() {
        let value = serde_json::to_value(file_of(&sample())).expect("serialize");
        assert_eq!(value["version"], 1);
        assert_eq!(value["name"], "My Label");
        assert_eq!(value["width_mm"], 40.0);
        assert_eq!(value["shape"], "Circle");
        assert!(value["elements"].is_array());
    }

    #[test]
    fn file_round_trips_text_and_svg() {
        let elements = sample();
        let json = serde_json::to_string(&file_of(&elements)).expect("serialize");
        let parsed: stored::File = serde_json::from_str(&json).expect("deserialize");
        let restored: Vec<Element> = parsed.elements.into_iter().map(Element::from).collect();
        assert_eq!(restored, elements);
    }

    #[test]
    fn created_display_is_relative_within_two_weeks_then_absolute() {
        use jiff::{tz::TimeZone, Timestamp};
        use std::time::Duration;

        // now = 2023-11-14 22:13:20 UTC.
        let now = Timestamp::from_second(1_700_000_000)
            .unwrap()
            .to_zoned(TimeZone::UTC);
        let at = |secs_before: u64| {
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 - secs_before)
        };

        assert_eq!(
            created_display(at(0), &now),
            Created::Recent {
                relative: "Today".to_owned(),
                absolute: "Nov 14 2023".to_owned(),
            }
        );
        assert_eq!(
            created_display(at(86_400), &now),
            Created::Recent {
                relative: "Yesterday".to_owned(),
                absolute: "Nov 13 2023".to_owned(),
            }
        );
        assert_eq!(
            created_display(at(7 * 86_400), &now),
            Created::Recent {
                relative: "7 days ago".to_owned(),
                absolute: "Nov 7 2023".to_owned(),
            }
        );
        // Older than two weeks: just the absolute date.
        assert_eq!(
            created_display(at(20 * 86_400), &now),
            Created::Absolute("Oct 25 2023".to_owned())
        );
    }

    #[test]
    fn load_rejects_an_unknown_version() {
        let id = "openlabel-test-badversion";
        std::fs::create_dir_all(dir()).expect("mkdir");
        std::fs::write(
            path_for(id),
            r#"{"version":999,"name":"x","width_mm":1.0,"height_mm":1.0,"shape":"Rectangle","elements":[]}"#,
        )
        .expect("write");

        let error = load(id).expect_err("reject");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        delete(id).ok();
    }
}
