//! The other model of `ka render`: which one it is, what is asked of it, and how the two share the
//! picture.

use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::glam::Vec3;
use kassets_render::{Company, Cut};

use crate::asked::{Making, setting};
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
    /// With --curtain, where the line is: from 0, at the left, to 1 [default: 0.5]
    #[arg(long, value_name = "SHARE", value_parser = share, allow_hyphen_values = true)]
    at: Option<f32>,
    /// The other model with one of its variants, by its name or by its file
    #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
    other_variant: Option<String>,
    /// When the other model is a script, the value of one of its settings. It may be given several
    /// times
    #[arg(long = "other-set", value_name = "NAME=VALUE", value_parser = setting)]
    other_settings: Vec<(String, String)>,
}

fn share(text: &str) -> Result<f32, String> {
    let share = text.parse::<f32>().ok();
    let share = share.filter(|share| (0.0..=1.0).contains(share));
    share.ok_or_else(|| "the line goes from 0 to 1".to_owned())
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
    /// `own` is what is asked of the first model.
    pub fn other(&self, own: &Making) -> Result<Option<Other<'_>>, Failure> {
        if self.at.is_some() && self.curtain.is_none() {
            let what = "--at goes with --curtain: it says where the line is";
            return Err(Failure::usage(what));
        }
        let (model, way) = match (&self.beside, &self.curtain) {
            (Some(model), _) => (model, Way::Beside),
            (None, Some(model)) => (model, Way::Curtain(self.at.unwrap_or(0.5))),
            (None, None) => {
                if self.other_variant.is_some() || !self.other_settings.is_empty() {
                    let what = "--other-variant and --other-set go with --beside or --curtain: they \
                                are about the other model";
                    return Err(Failure::usage(what));
                }
                return Ok(None);
            }
        };
        Ok(Some(Other {
            model,
            way,
            making: own.of_other(model, &self.other_settings),
            variant: self.other_variant.as_deref(),
        }))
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
