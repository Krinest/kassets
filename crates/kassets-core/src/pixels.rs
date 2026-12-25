//! How the pixels of a texture look from close. `docs/kassets-toml.md` says how a project keeps it.

/// Between two pixels of a texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Smooth,
    /// The pixels of the texture have sharp edges. From afar both are the same: a pixel of the
    /// picture then covers many of the texture.
    Sharp,
}

impl Filter {
    pub const ALL: [Self; 2] = [Self::Smooth, Self::Sharp];

    /// As it is written, in `kassets.toml` and on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Self::Smooth => "smooth",
            Self::Sharp => "sharp",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Smooth => Self::Sharp,
            Self::Sharp => Self::Smooth,
        }
    }
}
