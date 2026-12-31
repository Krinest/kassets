//! The other model of `ka render`: which one it is, what is asked of it, and how the two share the
//! picture.

use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::glam::Vec3;
use kassets_render::{Company, Cut};

use crate::asked::{Making, piece_variant, setting};
use crate::output::Failure;

// Not for the help, where it would be the one of the command.
#[derive(Args)]
pub struct Against {
    /// With another model at its right, both in real sizes: each has half of the picture. The same
    /// model may be given: it is then as its script is written
    #[arg(long, value_name = "MODEL", conflicts_with = "with_reference")]
    beside: Option<PathBuf>,
    /// With another model at the same place, both in real sizes: a line cuts the picture, and the
    /// other model is at its right
    #[arg(
        long,
        value_name = "MODEL",
        conflicts_with_all = ["beside", "with_reference"]
    )]
    curtain: Option<PathBuf>,
    /// With --curtain, where the line is: from 0, at the left, to 1 [default: 0.5]. With --motion,
    /// the time in seconds from its start
    #[arg(long, value_name = "SHARE OR SECONDS", allow_hyphen_values = true)]
    at: Option<f32>,
    /// The other model with one of its variants, by its name or by its file
    #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
    other_variant: Option<String>,
    /// When the other model is a script, the value of one of its settings. It may be given several
    /// times
    #[arg(long = "other-set", value_name = "NAME=VALUE", value_parser = setting)]
    other_settings: Vec<(String, String)>,
    /// When the other model is a script that places others, the variant of one of them, as
    /// --set-variant gives it. It may be given several times
    #[arg(
        long = "other-set-variant",
        value_name = "PART=NAME OR FILE",
        value_parser = piece_variant
    )]
    other_piece_variants: Vec<(String, String)>,
}

/// How the two share the picture.
#[derive(Clone, Copy)]
pub enum Way {
    Beside,
    /// Where the line is, as a share of the width.
    Curtain(f32),
}

/// The other model, as it was asked for.
pub struct Other<'a> {
    pub model: &'a Path,
    pub way: Way,
    pub making: Making,
    pub variant: Option<&'a str>,
}

impl Against {
    /// `own` is what is asked of the first model, and `has_motion` whether a moment of it is.
    pub fn other(&self, own: &Making, has_motion: bool) -> Result<Option<Other<'_>>, Failure> {
        if self.at.is_some() && self.curtain.is_none() && !has_motion {
            let what = "--at goes with --curtain, where it says where the line is, or with --motion, \
                        where it says the time";
            return Err(Failure::usage(what));
        }
        if let Some(at) = self.at.filter(|at| !(0.0..=1.0).contains(at))
            && self.curtain.is_some()
        {
            let what = format!("--at is {at}: the line goes from 0 to 1");
            return Err(Failure::usage(what));
        }
        let (model, way) = match (&self.beside, &self.curtain) {
            (Some(model), _) => (model, Way::Beside),
            (None, Some(model)) => (model, Way::Curtain(self.at.unwrap_or(0.5))),
            (None, None) => {
                if self.other_variant.is_some()
                    || !self.other_settings.is_empty()
                    || !self.other_piece_variants.is_empty()
                {
                    let what = "--other-variant, --other-set and --other-set-variant go with \
                                --beside or --curtain: they are about the other model";
                    return Err(Failure::usage(what));
                }
                return Ok(None);
            }
        };
        Ok(Some(Other {
            model,
            way,
            making: own.of_other(model, &self.other_settings, &self.other_piece_variants),
            variant: self.other_variant.as_deref(),
        }))
    }
}

impl Against {
    /// The time of the moment of `--motion`, in seconds.
    pub fn seconds(&self) -> Option<f32> {
        self.at
    }
}

impl Way {
    /// The other model, of this size, for whoever frames both.
    pub fn company(self, size: Vec3) -> Company {
        Company {
            size,
            is_beside: matches!(self, Self::Beside),
        }
    }

    /// What each has of a picture of this shape.
    pub fn cut(self, aspect: f32) -> Cut {
        let (line, apart) = match self {
            Self::Beside => (0.5, 1.0),
            Self::Curtain(line) => (line, 0.0),
        };
        Cut::new(aspect, aspect, line, apart, 1.0)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Beside => "beside",
            Self::Curtain(_) => "curtain",
        }
    }

    /// Where the line of a curtain is.
    pub fn at(self) -> Option<f32> {
        match self {
            Self::Beside => None,
            Self::Curtain(line) => Some(line),
        }
    }
}
