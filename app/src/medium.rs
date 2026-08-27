//! Saved print media (label stock): physical size, gap, and shape.
//!
//! Each medium is stored as `{id}.json`, where `id` is an opaque generated identifier
//! ([`new_id`]); the display name lives inside the file, so renaming never moves the file and
//! names need not be unique. A file is `{ "version": 1, "medium": {…} }` with the medium in a
//! frozen schema. [`load`] converts it to the current [`Medium`].

use std::io;
use std::path::PathBuf;

use base64::Engine;
use openlabel_core::PrinterModel;
use uuid::Uuid;

use crate::editor::{Canvas, Shape};
use crate::platform;

/// Where a medium comes from: created by the user (`Mine`) or a built-in preset (`System`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Author {
    Mine,
    System,
}

impl Author {
    pub const ALL: [Author; 2] = [Author::Mine, Author::System];

    pub fn label(self) -> &'static str {
        match self {
            Author::Mine => "Mine",
            Author::System => "System",
        }
    }
}

/// A saved label stock: its id, author, display name, physical dimensions and gap in
/// millimetres, plus its die-cut shape. `author` is a runtime attribute — persisted media are
/// always [`Author::Mine`]; [`system_media`] supplies the built-in [`Author::System`] presets.
#[derive(Clone, PartialEq, Debug)]
pub struct Medium {
    pub id: String,
    pub author: Author,
    pub name: String,
    pub width_mm: f32,
    pub height_mm: f32,
    pub gap_mm: f32,
    pub shape: Shape,
}

/// Generates a fresh, opaque medium identifier used as its file name.
#[must_use]
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

impl Medium {
    /// The design canvas for this medium, in millimetres (the full physical label).
    pub fn canvas(&self) -> Canvas {
        Canvas {
            w: self.width_mm,
            h: self.height_mm,
        }
    }

    /// A self-contained SVG data URI drawing the die-cut outline for a visual preview: rotated
    /// so the longest edge is horizontal (landscape), with the same soft graded fill and slate
    /// outline as the design-page artboard.
    #[must_use]
    pub fn preview_data_uri(&self) -> String {
        let long = self.width_mm.max(self.height_mm).max(1.0);
        let short = self.width_mm.min(self.height_mm).max(1.0);
        let (w, h) = (long, short);
        let stroke = (long * 0.02).max(0.3);
        let (iw, ih) = (w - 2.0 * stroke, h - 2.0 * stroke);
        let shape = match self.shape {
            Shape::Rectangle => format!(
                "<rect x='{stroke}' y='{stroke}' width='{iw}' height='{ih}' fill='url(#g)' stroke='#94a3b8' stroke-width='{stroke}'/>"
            ),
            Shape::Rounded => {
                let r = short * 0.15;
                format!(
                    "<rect x='{stroke}' y='{stroke}' width='{iw}' height='{ih}' rx='{r}' ry='{r}' fill='url(#g)' stroke='#94a3b8' stroke-width='{stroke}'/>"
                )
            }
            Shape::Circle => format!(
                "<ellipse cx='{cx}' cy='{cy}' rx='{rx}' ry='{ry}' fill='url(#g)' stroke='#94a3b8' stroke-width='{stroke}'/>",
                cx = w / 2.0,
                cy = h / 2.0,
                rx = w / 2.0 - stroke,
                ry = h / 2.0 - stroke
            ),
        };
        let defs = "<defs><linearGradient id='g' x1='0' y1='0' x2='0' y2='1'>\
            <stop offset='0' stop-color='#f3f4f6'/><stop offset='1' stop-color='#dfe3e8'/>\
            </linearGradient></defs>";
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {w} {h}' preserveAspectRatio='xMidYMid meet'>{defs}{shape}</svg>"
        );
        format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(svg)
        )
    }
}

/// `model`'s imageable area in millimetres. Smaller than some label stock, so the design layer
/// marks the region outside it as unprintable.
pub fn imageable(model: PrinterModel) -> Canvas {
    let (w, h) = openlabel_core::imageable_mm(model);
    Canvas { w, h }
}

fn invalid_data(error: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

/// Frozen saved-file schema and its conversions to the current [`Medium`].
mod stored {
    use serde::{Deserialize, Serialize};

    use crate::editor::Shape;

    use super::Medium;

    pub const VERSION: u32 = 1;

    /// A saved file: a version plus the medium in the current frozen schema.
    #[derive(Serialize, Deserialize)]
    pub struct File {
        pub version: u32,
        pub medium: v1::Medium,
    }

    /// Frozen medium schema, version 1.
    pub mod v1 {
        use serde::{Deserialize, Serialize};

        #[derive(Serialize, Deserialize, Clone, Copy)]
        pub enum Shape {
            Rectangle,
            Rounded,
            Circle,
        }

        #[derive(Serialize, Deserialize)]
        pub struct Medium {
            pub name: String,
            pub width_mm: f32,
            pub height_mm: f32,
            pub gap_mm: f32,
            pub shape: Shape,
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

    impl From<&Medium> for v1::Medium {
        fn from(medium: &Medium) -> Self {
            v1::Medium {
                name: medium.name.clone(),
                width_mm: medium.width_mm,
                height_mm: medium.height_mm,
                gap_mm: medium.gap_mm,
                shape: medium.shape.into(),
            }
        }
    }

    impl v1::Medium {
        /// Rebuilds a runtime [`Medium`] from this stored medium plus its file `id`. Persisted
        /// media are always [`super::Author::Mine`].
        pub fn into_medium(self, id: String) -> Medium {
            Medium {
                id,
                author: super::Author::Mine,
                name: self.name,
                width_mm: self.width_mm,
                height_mm: self.height_mm,
                gap_mm: self.gap_mm,
                shape: self.shape.into(),
            }
        }
    }
}

/// The built-in [`Author::System`] media presets.
#[must_use]
pub fn system_media() -> Vec<Medium> {
    [
        ("system-14x40", "14 × 40 mm", 14.0, 40.0, 2.0, Shape::Rectangle),
        ("system-40x30", "40 × 30 mm", 40.0, 30.0, 2.0, Shape::Rectangle),
        ("system-30x15", "30 × 15 mm", 30.0, 15.0, 2.0, Shape::Rounded),
        ("system-20x20", "20 × 20 mm", 20.0, 20.0, 2.0, Shape::Circle),
        ("system-4x6in", "4 × 6 in (102 × 152 mm)", 101.6, 152.4, 3.0, Shape::Rectangle),
        ("system-102x76", "102 × 76 mm", 101.6, 76.2, 3.0, Shape::Rectangle),
        ("system-57x32", "57 × 32 mm", 57.0, 32.0, 3.0, Shape::Rounded),
    ]
    .into_iter()
    .map(|(id, name, width_mm, height_mm, gap_mm, shape)| Medium {
        id: id.to_owned(),
        author: Author::System,
        name: name.to_owned(),
        width_mm,
        height_mm,
        gap_mm,
        shape,
    })
    .collect()
}

fn dir() -> PathBuf {
    platform::cache_base().join("media")
}

fn path_for(id: &str) -> PathBuf {
    dir().join(format!("{id}.json"))
}

/// Returns saved medium ids, sorted.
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

/// Loads every saved medium, sorted by id. Media that fail to load are skipped.
pub fn all() -> Vec<Medium> {
    list().into_iter().filter_map(|id| load(&id).ok()).collect()
}

/// Saves `medium` to `{medium.id}.json`, creating or overwriting it.
pub fn save(medium: &Medium) -> io::Result<()> {
    std::fs::create_dir_all(dir())?;
    let file = stored::File {
        version: stored::VERSION,
        medium: medium.into(),
    };
    let json = serde_json::to_string_pretty(&file).map_err(invalid_data)?;
    std::fs::write(path_for(&medium.id), json)?;
    Ok(())
}

/// Loads the medium `id`. An unknown file version is an error.
pub fn load(id: &str) -> io::Result<Medium> {
    let json = std::fs::read_to_string(path_for(id))?;
    let file: stored::File = serde_json::from_str(&json).map_err(invalid_data)?;
    if file.version != stored::VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported medium version {}", file.version),
        ));
    }
    Ok(file.medium.into_medium(id.to_owned()))
}

/// Deletes the medium `id`, if it exists.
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

    fn sample() -> Medium {
        Medium {
            id: "openlabel-test-medium".to_owned(),
            author: Author::Mine,
            name: "My Roll".to_owned(),
            width_mm: 40.0,
            height_mm: 30.0,
            gap_mm: 3.0,
            shape: Shape::Rounded,
        }
    }

    #[test]
    fn shipping_label_presets_are_available_for_a_desktop_printer() {
        let media = system_media();
        let four_by_six = media
            .iter()
            .find(|medium| medium.id == "system-4x6in")
            .expect("4x6 preset");
        assert!((four_by_six.width_mm - 101.6).abs() < f32::EPSILON);
        assert!((four_by_six.height_mm - 152.4).abs() < f32::EPSILON);
    }

    #[test]
    fn canvas_is_the_physical_size_in_mm() {
        let canvas = sample().canvas();
        assert!((canvas.w - 40.0).abs() < f32::EPSILON);
        assert!((canvas.h - 30.0).abs() < f32::EPSILON);
    }

    #[test]
    fn save_load_delete_round_trip() {
        let medium = sample();
        save(&medium).expect("save");
        assert!(list().contains(&medium.id));
        assert_eq!(load(&medium.id).expect("load"), medium);

        delete(&medium.id).expect("delete");
        assert!(!list().contains(&medium.id));
    }

    #[test]
    fn load_rejects_an_unknown_version() {
        let id = "openlabel-test-medium-badversion";
        std::fs::create_dir_all(dir()).expect("mkdir");
        std::fs::write(
            path_for(id),
            r#"{"version":999,"medium":{"name":"x","width_mm":1.0,"height_mm":1.0,"gap_mm":0.0,"shape":"Rectangle"}}"#,
        )
        .expect("write");

        let error = load(id).expect_err("reject");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        delete(id).ok();
    }
}
