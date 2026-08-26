use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tiny_skia::{Pixmap, Transform};

use crate::{LABEL_HEIGHT_DOTS, LABEL_WIDTH_DOTS};

#[derive(Debug, thiserror::Error)]
pub enum Error {
  #[error("io error: {0}")]
  Io(#[from] std::io::Error),
  #[error("invalid svg: {0}")]
  InvalidSvg(String),
  #[error(
    "svg dimensions must be {expected_width}x{expected_height}, got {actual_width}x{actual_height}"
  )]
  InvalidSvgDimensions {
    expected_width: u32,
    expected_height: u32,
    actual_width: u32,
    actual_height: u32,
  },
  #[error("failed to allocate pixel buffer")]
  PixelBufferAllocationFailed,
  #[error("font directory does not exist: {0}")]
  FontDirectoryNotFound(PathBuf),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct SvgOptions {
  pub scale_mode: ScaleMode,
  pub font_dir: Option<PathBuf>,
}

impl Default for SvgOptions {
  fn default() -> Self {
    Self {
      scale_mode: ScaleMode::Exact,
      font_dir: None,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleMode {
  Exact,
  Fit,
  Stretch,
}

pub fn render_file(path: impl AsRef<Path>, options: &SvgOptions) -> Result<Vec<u8>> {
  let svg = std::fs::read_to_string(path)?;
  render(&svg, options)
}

pub fn render_template(
  svg: &str,
  variables: &BTreeMap<String, String>,
  options: &SvgOptions,
) -> Result<Vec<u8>> {
  render(&replace_template_vars(svg, variables), options)
}

pub fn replace_template_vars(svg: &str, variables: &BTreeMap<String, String>) -> String {
  let mut rendered = svg.to_string();
  for (key, value) in variables {
    rendered = rendered.replace(&format!("{{{{{key}}}}}"), &escape_xml(value));
  }
  rendered
}

pub fn render(svg: &str, options: &SvgOptions) -> Result<Vec<u8>> {
  let usvg_options = usvg_options(options)?;
  let tree = usvg::Tree::from_str(svg, &usvg_options)
    .map_err(|error| Error::InvalidSvg(error.to_string()))?;
  let svg_size = tree.size();
  let svg_width = svg_size.width().round() as u32;
  let svg_height = svg_size.height().round() as u32;
  let target_width = LABEL_WIDTH_DOTS as u32;
  let target_height = LABEL_HEIGHT_DOTS as u32;

  if options.scale_mode == ScaleMode::Exact
    && (svg_width != target_width || svg_height != target_height)
  {
    return Err(Error::InvalidSvgDimensions {
      expected_width: target_width,
      expected_height: target_height,
      actual_width: svg_width,
      actual_height: svg_height,
    });
  }

  let mut pixmap =
    Pixmap::new(target_width, target_height).ok_or(Error::PixelBufferAllocationFailed)?;
  pixmap.fill(tiny_skia::Color::WHITE);
  resvg::render(
    &tree,
    transform_for(options.scale_mode, svg_width, svg_height),
    &mut pixmap.as_mut(),
  );

  Ok(rgba_to_grayscale(pixmap.data()))
}

fn usvg_options(svg_options: &SvgOptions) -> Result<usvg::Options<'static>> {
  let mut options = usvg::Options::default();
  {
    let fontdb = options.fontdb_mut();
    if let Some(font_dir) = &svg_options.font_dir {
      if !font_dir.is_dir() {
        return Err(Error::FontDirectoryNotFound(font_dir.clone()));
      }
      fontdb.load_fonts_dir(font_dir);
    }
    fontdb.load_system_fonts();
    options.font_family = select_font_family(fontdb)
      .unwrap_or("sans-serif")
      .to_string();
  }
  Ok(options)
}

fn select_font_family(fontdb: &fontdb::Database) -> Option<&'static str> {
  for family in [
    "Fira Code",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Source Code Pro",
    "Nimbus Mono PS",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "Droid Sans",
    "Nimbus Sans",
  ] {
    let query = fontdb::Query {
      families: &[fontdb::Family::Name(family)],
      weight: fontdb::Weight::NORMAL,
      stretch: fontdb::Stretch::Normal,
      style: fontdb::Style::Normal,
    };
    if fontdb.query(&query).is_some() {
      return Some(family);
    }
  }
  None
}

fn transform_for(scale_mode: ScaleMode, svg_width: u32, svg_height: u32) -> Transform {
  let target_width = LABEL_WIDTH_DOTS as f32;
  let target_height = LABEL_HEIGHT_DOTS as f32;
  let svg_width = svg_width.max(1) as f32;
  let svg_height = svg_height.max(1) as f32;

  match scale_mode {
    ScaleMode::Exact => Transform::identity(),
    ScaleMode::Stretch => {
      Transform::from_scale(target_width / svg_width, target_height / svg_height)
    }
    ScaleMode::Fit => {
      let scale = (target_width / svg_width).min(target_height / svg_height);
      let x = (target_width - svg_width * scale) / 2.0;
      let y = (target_height - svg_height * scale) / 2.0;
      Transform::from_translate(x, y).pre_scale(scale, scale)
    }
  }
}

fn rgba_to_grayscale(rgba: &[u8]) -> Vec<u8> {
  rgba
    .chunks_exact(4)
    .map(|pixel| {
      let r = f32::from(pixel[0]);
      let g = f32::from(pixel[1]);
      let b = f32::from(pixel[2]);
      (0.299 * r + 0.587 * g + 0.114 * b).round() as u8
    })
    .collect()
}

fn escape_xml(value: &str) -> String {
  let mut escaped = String::new();
  for character in value.chars() {
    match character {
      '&' => escaped.push_str("&amp;"),
      '<' => escaped.push_str("&lt;"),
      '>' => escaped.push_str("&gt;"),
      '"' => escaped.push_str("&quot;"),
      '\'' => escaped.push_str("&apos;"),
      _ => escaped.push(character),
    }
  }
  escaped
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::{LABEL_HEIGHT_DOTS, LABEL_WIDTH_DOTS};

  #[test]
  fn replaces_template_variables_with_escaped_values() {
    let mut variables = BTreeMap::new();
    variables.insert("name".to_string(), "A&B <C> \"D\"".to_string());

    assert_eq!(
      replace_template_vars("<text>{{name}}</text>", &variables),
      "<text>A&amp;B &lt;C&gt; &quot;D&quot;</text>"
    );
  }

  #[test]
  fn exact_size_svg_renders_to_final_p21_pixels() {
    let pixels = render(&minimal_svg(96, 284), &SvgOptions::default()).unwrap();
    assert_eq!(pixels.len(), LABEL_WIDTH_DOTS * LABEL_HEIGHT_DOTS);
  }

  #[test]
  fn renders_text_with_system_fonts() {
    let pixels = render(&minimal_svg(96, 284), &SvgOptions::default()).unwrap();
    assert!(pixels.iter().any(|pixel| *pixel < 128));
  }

  #[test]
  fn exact_mode_rejects_wrong_dimensions() {
    let error = render(&minimal_svg(10, 10), &SvgOptions::default()).unwrap_err();
    assert!(matches!(error, Error::InvalidSvgDimensions { .. }));
  }

  #[test]
  fn fit_mode_accepts_wrong_dimensions() {
    let pixels = render(
      &minimal_svg(10, 10),
      &SvgOptions {
        scale_mode: ScaleMode::Fit,
        font_dir: None,
      },
    )
    .unwrap();
    assert_eq!(pixels.len(), LABEL_WIDTH_DOTS * LABEL_HEIGHT_DOTS);
  }

  /// The output is row-major portrait (`LABEL_WIDTH_DOTS` across, `LABEL_HEIGHT_DOTS`
  /// down) with the same orientation as the input SVG: a top-half-black source lands in
  /// the top rows of the raster, not a rotated edge.
  #[test]
  fn render_preserves_input_orientation() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="284"><rect width="96" height="142" fill="black"/><rect y="142" width="96" height="142" fill="white"/></svg>"#;
    let pixels = render(svg, &SvgOptions::default()).unwrap();

    let ink_in = |row: usize| {
      let start = row * LABEL_WIDTH_DOTS;
      pixels[start..start + LABEL_WIDTH_DOTS]
        .iter()
        .all(|pixel| *pixel < 128)
    };
    assert!(ink_in(10), "top rows should be black");
    assert!(!ink_in(LABEL_HEIGHT_DOTS - 10), "bottom rows should be white");
  }

  fn minimal_svg(width: u32, height: u32) -> String {
    format!(
      r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><rect width="100%" height="100%" fill="white"/><text x="4" y="20">Hello</text></svg>"#
    )
  }
}
