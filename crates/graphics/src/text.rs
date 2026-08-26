use std::path::Path;

use fontdue::Font;
use fontdue::layout::{CoordinateSystem, Layout, LayoutSettings, TextStyle};

use crate::{LANDSCAPE_HEIGHT_DOTS, LANDSCAPE_WIDTH_DOTS, rotate_clockwise};

#[derive(Debug, thiserror::Error)]
pub enum Error {
  #[error("io error: {0}")]
  Io(#[from] std::io::Error),
  #[error("no usable system font found")]
  FontNotFound,
  #[error("invalid font: {0}")]
  InvalidFont(String),
  #[error("text is empty")]
  EmptyText,
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct TextOptions {
  pub font_size: f32,
  pub margin: usize,
}

impl Default for TextOptions {
  fn default() -> Self {
    Self {
      font_size: 24.0,
      margin: 4,
    }
  }
}

pub fn render(text: &str, options: &TextOptions) -> Result<Vec<u8>> {
  let font = load_system_font()?;
  render_with_font(&font, text, options)
}

pub fn render_with_font_file(
  path: impl AsRef<Path>,
  text: &str,
  options: &TextOptions,
) -> Result<Vec<u8>> {
  let bytes = std::fs::read(path)?;
  let font = Font::from_bytes(bytes, fontdue::FontSettings::default())
    .map_err(|error| Error::InvalidFont(error.to_string()))?;
  render_with_font(&font, text, options)
}

pub fn render_with_font(font: &Font, text: &str, options: &TextOptions) -> Result<Vec<u8>> {
  let pixels = render_text_pixels(
    font,
    text,
    options,
    LANDSCAPE_WIDTH_DOTS,
    LANDSCAPE_HEIGHT_DOTS,
  )?;
  Ok(rotate_clockwise(
    &pixels,
    LANDSCAPE_WIDTH_DOTS,
    LANDSCAPE_HEIGHT_DOTS,
  ))
}

fn load_system_font() -> Result<Font> {
  let mut db = fontdb::Database::new();
  db.load_system_fonts();

  for family in [
    fontdb::Family::SansSerif,
    fontdb::Family::Name("Noto Sans"),
    fontdb::Family::Name("DejaVu Sans"),
    fontdb::Family::Name("Liberation Sans"),
    fontdb::Family::Name("Droid Sans"),
    fontdb::Family::Name("Nimbus Sans"),
  ] {
    let query = fontdb::Query {
      families: &[family],
      weight: fontdb::Weight::NORMAL,
      stretch: fontdb::Stretch::Normal,
      style: fontdb::Style::Normal,
    };
    if let Some(id) = db.query(&query) {
      if let Some(font) = load_font_face(&db, id)? {
        return Ok(font);
      }
    }
  }

  for face in db.faces() {
    if let Some(font) = load_font_face(&db, face.id)? {
      return Ok(font);
    }
  }

  Err(Error::FontNotFound)
}

fn load_font_face(db: &fontdb::Database, id: fontdb::ID) -> Result<Option<Font>> {
  let face = db.face(id).ok_or(Error::FontNotFound)?;
  let bytes = match &face.source {
    fontdb::Source::File(path) => std::fs::read(path)?,
    fontdb::Source::Binary(data) => data.as_ref().as_ref().to_vec(),
    fontdb::Source::SharedFile(path, _) => std::fs::read(path)?,
  };
  match Font::from_bytes(bytes, fontdue::FontSettings::default()) {
    Ok(font) => Ok(Some(font)),
    Err(_) => Ok(None),
  }
}

fn render_text_pixels(
  font: &Font,
  text: &str,
  options: &TextOptions,
  width: usize,
  height: usize,
) -> Result<Vec<u8>> {
  let text = text.trim();
  if text.is_empty() {
    return Err(Error::EmptyText);
  }
  let margin = options
    .margin
    .min((width.min(height) / 2).saturating_sub(1)) as f32;
  let max_width = width as f32 - margin * 2.0;
  let max_height = height as f32 - margin * 2.0;
  let mut font_size = options.font_size.max(6.0);
  let glyphs = loop {
    let wrapped = wrap_text(text, font, font_size, max_width);
    let glyphs = layout_text(font, &wrapped, font_size, max_width, max_height);
    let height = glyphs
      .iter()
      .map(|glyph| glyph.y + glyph.height as f32)
      .fold(0.0_f32, f32::max);
    if height <= max_height || font_size <= 6.0 {
      break glyphs;
    }
    font_size -= 1.0;
  };
  let mut pixels = vec![255_u8; width * height];
  for glyph in glyphs {
    let (metrics, bitmap) = font.rasterize_config(glyph.key);
    for y in 0..metrics.height {
      for x in 0..metrics.width {
        if bitmap[y * metrics.width + x] < 128 {
          continue;
        }
        let px = margin as i32 + glyph.x.round() as i32 + x as i32;
        let py = margin as i32 + glyph.y.round() as i32 + y as i32;
        if px >= 0 && py >= 0 && px < width as i32 && py < height as i32 {
          pixels[py as usize * width + px as usize] = 0;
        }
      }
    }
  }
  Ok(pixels)
}

fn wrap_text(text: &str, font: &Font, font_size: f32, max_width: f32) -> String {
  let mut output = String::new();
  let mut line = String::new();

  for word in text.split_whitespace() {
    let candidate = if line.is_empty() {
      word.to_string()
    } else {
      format!("{line} {word}")
    };

    if measure_text(font, &candidate, font_size) <= max_width || line.is_empty() {
      line = candidate;
    } else {
      if !output.is_empty() {
        output.push('\n');
      }
      output.push_str(&line);
      line.clear();
      line.push_str(word);
    }
  }

  if !line.is_empty() {
    if !output.is_empty() {
      output.push('\n');
    }
    output.push_str(&line);
  }

  output
}

fn measure_text(font: &Font, text: &str, font_size: f32) -> f32 {
  text
    .chars()
    .map(|character| font.metrics(character, font_size).advance_width)
    .sum()
}

fn layout_text(
  font: &Font,
  text: &str,
  font_size: f32,
  max_width: f32,
  max_height: f32,
) -> Vec<fontdue::layout::GlyphPosition> {
  let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
  layout.reset(&LayoutSettings {
    x: 0.0,
    y: 0.0,
    max_width: Some(max_width),
    max_height: Some(max_height),
    horizontal_align: fontdue::layout::HorizontalAlign::Center,
    vertical_align: fontdue::layout::VerticalAlign::Middle,
    ..LayoutSettings::default()
  });
  layout.append(&[font], &TextStyle::new(text, font_size, 0));
  layout.glyphs().to_vec()
}
