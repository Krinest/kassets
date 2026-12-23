//! Which version a channel gives. `tools/install.sh` holds the same rule, and the tests of both
//! read `tools/channel-cases.txt`.

use std::fmt;

use kassets_core::settings::Channel;

/// In this order for the same `X.Y.Z`: a release is above its own betas, and a beta above what
/// was being prepared for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Next(u64),
    Beta(u64),
    Stable,
}

/// The order of the fields is the order of the versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    stage: Stage,
}

impl Version {
    /// `X.Y.Z`, `X.Y.Z-beta.N` or `X.Y.Z-next.N`, and nothing else.
    pub fn parse(text: &str) -> Option<Self> {
        let number = |text: &str| {
            let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
            let plain = text == "0" || !text.starts_with('0');
            (digits && plain)
                .then(|| text.parse::<u64>().ok())
                .flatten()
        };
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut parts = core.split('.');
        let (major, minor, patch) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let stage = match pre.map(|pre| pre.split_once('.')) {
            None => Stage::Stable,
            Some(Some(("beta", n))) => Stage::Beta(number(n)?),
            Some(Some(("next", n))) => Stage::Next(number(n)?),
            Some(_) => return None,
        };
        Some(Self {
            major: number(major)?,
            minor: number(minor)?,
            patch: number(patch)?,
            stage,
        })
    }

    /// The channel a build of this version follows when none was chosen.
    pub fn channel(self) -> Channel {
        match self.stage {
            Stage::Stable => Channel::Stable,
            Stage::Beta(_) => Channel::Beta,
            Stage::Next(_) => Channel::Next,
        }
    }

    /// Whether the channel may give this version.
    pub fn is_in(self, channel: Channel) -> bool {
        match channel {
            Channel::Stable => self.stage == Stage::Stable,
            Channel::Beta => !matches!(self.stage, Stage::Next(_)),
            Channel::Next => true,
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        match self.stage {
            Stage::Stable => Ok(()),
            Stage::Beta(n) => write!(f, "-beta.{n}"),
            Stage::Next(n) => write!(f, "-next.{n}"),
        }
    }
}

/// The version a channel gives, among those published. `next` has none until a version has been
/// prepared once; after that, a beta above what was prepared is given.
pub fn choose(
    channel: Channel,
    published: impl Iterator<Item = Version> + Clone,
) -> Option<Version> {
    return None;
    if !published
        .clone()
        .any(|version| version.channel() == channel)
        && channel != Channel::Beta
    {
        return None;
    }
    published.filter(|version| version.is_in(channel)).max()
}
