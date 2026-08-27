//! The printers this app can drive, and the geometry each one imposes.
//!
//! Both speak TSPL, but they sit at opposite ends of the range: the Nelko P21 images one
//! fixed 96 x 284 dot frame at 203 dpi no matter what stock is loaded, while the Phomemo
//! D530 Pro is a 300 dpi desktop unit whose raster is sized per job from the label. Every
//! geometry decision in the app resolves through [`PrinterModel`] so neither printer's
//! constants leak into the render or UI layers.

use nelko_p21_rs::d530::DPI as D530_DPI;
use nelko_p21_rs::pixels::P21_TARGET;
use nelko_p21_rs::Target;

/// The longest label the D530 Pro is driven with, in dots — 6 in at 300 dpi, the length of
/// the 4 x 6 shipping label it is sold around. Longer stock is imaged to its first 6 in.
const D530_MAX_LENGTH_DOTS: usize = 1800;

/// The D530 Pro's imageable width in dots, rounded down to a whole byte from the head's
/// 108 mm maximum print width.
const D530_HEAD_WIDTH_DOTS: usize = 1272;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrinterModel {
    #[default]
    NelkoP21,
    PhomemoD530Pro,
}

impl PrinterModel {
    /// Identifies a model from the name a printer advertises over Bluetooth.
    ///
    /// Anything unrecognized reads as [`PrinterModel::NelkoP21`]: it is the model this app
    /// shipped with, and its fixed small frame is the safe guess — a design sized for it
    /// prints on a bigger machine, where the reverse would overrun the head.
    #[must_use]
    pub fn from_device_name(name: &str) -> Self {
        let name = name.to_ascii_uppercase();
        if name.contains("D530") {
            Self::PhomemoD530Pro
        } else {
            Self::NelkoP21
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NelkoP21 => "Nelko P21",
            Self::PhomemoD530Pro => "Phomemo D530 Pro",
        }
    }

    #[must_use]
    pub fn dpi(self) -> u16 {
        match self {
            Self::NelkoP21 => P21_TARGET.dpi,
            Self::PhomemoD530Pro => D530_DPI,
        }
    }

    /// Whether the printer reports a battery level. Mains-powered units do not, and asking
    /// them wastes a transport round trip on a command they never answer.
    #[must_use]
    pub fn has_battery(self) -> bool {
        matches!(self, Self::NelkoP21)
    }

    /// Whether the printer reads an RFID tag off the label roll and reports the stock it
    /// found. Only the P21 does; for the D530 Pro the loaded stock is whatever the user says.
    #[must_use]
    pub fn reads_label_tag(self) -> bool {
        matches!(self, Self::NelkoP21)
    }

    /// The head's imageable area in millimetres, `(width, height)`. Label stock may be larger
    /// — the design layer treats the excess as unprintable margin.
    #[must_use]
    pub fn imageable_mm(self) -> (f32, f32) {
        self.max_target().size_mm()
    }

    /// The dot grid a design occupying `canvas_mm` is rendered and packed to.
    ///
    /// The P21 ignores the canvas: its payload is always one whole-label frame. The D530 Pro
    /// sizes the raster to the design, clamped to what the head can image.
    #[must_use]
    pub fn target_for(self, canvas_mm: (f32, f32)) -> Target {
        match self {
            Self::NelkoP21 => P21_TARGET,
            Self::PhomemoD530Pro => {
                let max = self.max_target();
                let fitted = Target::from_mm(canvas_mm.0, canvas_mm.1, D530_DPI);
                Target::new(
                    fitted.width_dots.min(max.width_dots),
                    fitted.height_dots.min(max.height_dots),
                    D530_DPI,
                )
            }
        }
    }

    fn max_target(self) -> Target {
        match self {
            Self::NelkoP21 => P21_TARGET,
            Self::PhomemoD530Pro => {
                Target::new(D530_HEAD_WIDTH_DOTS, D530_MAX_LENGTH_DOTS, D530_DPI)
            }
        }
    }
}

/// The geometry of one print job: which printer, the physical label loaded in it, and the dot
/// grid the payload is packed to. Rendering and printing must agree on the grid, so both read
/// it from the same value rather than each deriving one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintJob {
    pub model: PrinterModel,
    /// The full physical label in millimetres, `(width, height)`.
    pub label_mm: (f32, f32),
    pub target: Target,
}

impl PrintJob {
    /// A job printing a design that occupies `canvas_mm` onto `label_mm` stock. `canvas_mm`
    /// is the printable canvas the design was authored against, which is the label clamped to
    /// the head's imageable area.
    #[must_use]
    pub fn new(model: PrinterModel, label_mm: (f32, f32), canvas_mm: (f32, f32)) -> Self {
        Self {
            model,
            label_mm,
            target: model.target_for(canvas_mm),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nelko_p21_rs::d530::MAX_PRINT_WIDTH_MM;

    #[test]
    fn device_names_map_to_models_case_insensitively() {
        for name in ["D530Pro", "Phomemo_D530", "d530pro-1A2B"] {
            assert_eq!(
                PrinterModel::from_device_name(name),
                PrinterModel::PhomemoD530Pro,
                "{name}"
            );
        }
        for name in ["P21", "Nelko P21", "", "Some Speaker"] {
            assert_eq!(
                PrinterModel::from_device_name(name),
                PrinterModel::NelkoP21,
                "{name}"
            );
        }
    }

    #[test]
    fn the_p21_target_ignores_the_canvas() {
        let model = PrinterModel::NelkoP21;
        assert_eq!(model.target_for((12.0, 35.5)), P21_TARGET);
        assert_eq!(model.target_for((100.0, 150.0)), P21_TARGET);
        assert_eq!(model.target_for((1.0, 1.0)), P21_TARGET);
    }

    #[test]
    fn the_d530_target_follows_the_canvas() {
        let target = PrinterModel::PhomemoD530Pro.target_for((50.8, 25.4));
        assert_eq!(target.width_dots, 600);
        assert_eq!(target.height_dots, 300);
        assert_eq!(target.dpi, 300);
    }

    #[test]
    fn a_canvas_larger_than_the_head_is_clamped_to_it() {
        let target = PrinterModel::PhomemoD530Pro.target_for((200.0, 400.0));
        assert_eq!(target.width_dots, D530_HEAD_WIDTH_DOTS);
        assert_eq!(target.height_dots, D530_MAX_LENGTH_DOTS);
    }

    #[test]
    fn imageable_areas_match_each_head() {
        let (width, height) = PrinterModel::NelkoP21.imageable_mm();
        assert!((width - 12.01).abs() < 0.05);
        assert!((height - 35.54).abs() < 0.05);

        let (width, height) = PrinterModel::PhomemoD530Pro.imageable_mm();
        assert!(width <= MAX_PRINT_WIDTH_MM, "{width} exceeds the head");
        assert!((width - 107.7).abs() < 0.2);
        assert!((height - 152.4).abs() < 0.2);
    }

    #[test]
    fn a_job_renders_and_prints_against_one_grid() {
        let job = PrintJob::new(PrinterModel::PhomemoD530Pro, (101.6, 152.4), (101.6, 152.4));
        assert_eq!(job.target, job.model.target_for((101.6, 152.4)));
        assert_eq!(job.target.len(), 150 * 1800);
    }
}
