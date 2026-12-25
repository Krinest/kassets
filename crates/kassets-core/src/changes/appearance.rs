//! What a part looks like, apart from the part: it can be put on another one.

use std::convert::Infallible;

use super::layers::MOST_HELD;
use super::{Changes, Layer, LayerId, Layers, Said, Setting, Settings, Target};

/// The settings and the layers of a part. It says neither where they were, nor whether the part was
/// hidden. What it does not say is as the model of the part that takes it says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    /// Never as opened: there is no model here.
    settings: Settings,
    /// From the lowest to the highest, numbered from 1.
    layers: Vec<Layer>,
}

fn told<T>(said: Option<Said<T>>) -> Option<Said<T>> {
    said.and_then(Said::value).map(Said::To)
}

impl Appearance {
    /// The numbers of the layers are given again: they are not those of the part.
    pub fn new(settings: Settings, layers: impl IntoIterator<Item = Layer>) -> Self {
        let numbers = (1..).map_while(LayerId::new);
        let layers = layers.into_iter().take(MOST_HELD).zip(numbers);
        Self {
            settings: Settings {
                texture: told(settings.texture),
                pattern: told(settings.pattern),
                tint: told(settings.tint),
                roughness: told(settings.roughness),
                metallic: told(settings.metallic),
                hidden: false,
            },
            layers: layers.map(|(layer, id)| Layer { id, ..layer }).collect(),
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// All that is to be set for a part to have it.
    pub(super) fn to_set(&self) -> [Setting; 5] {
        let all = &self.settings;
        [
            Setting::Texture(all.texture.clone().unwrap_or(Said::AsOpened)),
            Setting::Pattern(all.pattern.unwrap_or(Said::AsOpened)),
            Setting::Tint(all.tint.unwrap_or(Said::AsOpened)),
            Setting::Roughness(all.roughness.unwrap_or(Said::AsOpened)),
            Setting::Metallic(all.metallic.unwrap_or(Said::AsOpened)),
        ]
    }

    /// The same as changes, for what is done with the pictures of these.
    fn as_changes(&self) -> Changes {
        let mut changes = Changes::default();
        changes.put(Target::Model, self.settings.clone());
        let layers = Layers {
            list: self.layers.clone(),
            ..Layers::default()
        };
        changes.put_layers(Target::Model, layers);
        changes
    }

    /// What `to` makes of the changes that say the same. It only touches the textures.
    pub(crate) fn with_changes<E>(
        &self,
        to: impl FnOnce(&Changes) -> Result<Changes, E>,
    ) -> Result<Self, E> {
        let changes = to(&self.as_changes())?;
        let layers = changes.layers(&Target::Model);
        Ok(Self::new(changes.get(&Target::Model), layers.list))
    }

    /// See [`Changes::rebased`].
    pub(crate) fn rebased(&self, from: &str, to: &str) -> Self {
        let rebased = |changes: &Changes| Ok::<_, Infallible>(changes.rebased(from, to));
        let Ok(look) = self.with_changes(rebased);
        look
    }
}
