//! The zones of the model that is shown: they are put on it away from the window, whenever its changes say
//! others, and it is then another model that takes the place of the one before. What is done to one of them
//! in the list is here too; how one is chosen on the picture is in `choosing.rs`.

use gpui_design_system::Rename;
use gpui_kit::{AppContext, Context, SharedString, Window};
use kassets_core::changes::{Target, is_zone_name};
use kassets_core::zones::Unfound;

use super::{Coming, Model, ModelView};
use crate::output::shown;
use crate::window::choice::How;
use crate::window::zoned::{self, Shared, Wanted, Way, Wish};

/// Why a name is not one of a zone.
const NOT_A_NAME: &str = "A name is one line of 200 letters at most.";

#[derive(Default)]
pub struct Zoning {
    /// What was worked out for the reading of this number.
    worked: Option<(u64, Shared)>,
    putting: Option<Putting>,
    /// The one that was just made, corrected or named: it is chosen once the model has it.
    pub awaited: Option<Target>,
    /// The model wears what it wore until then: a zone that has another name is not without its colour
    /// meanwhile, nor is one that was corrected seen as it was.
    pub is_worn_still: bool,
    /// The zone whose name is typed.
    naming: Option<Target>,
}

/// Zones on their way to a model.
struct Putting {
    read: u64,
    wanted: Wanted,
    _way: Way,
}

impl Zoning {
    /// Another model is wanted: those that are on their way are given up.
    pub fn give_up(&mut self) {
        self.putting = None;
        self.awaited = None;
        self.is_worn_still = false;
        self.naming = None;
    }

    pub fn is_naming(&self) -> bool {
        self.naming.is_some()
    }

    /// What was worked out for a model, to go on from there.
    pub fn worked(&mut self, read: u64) -> Shared {
        if self.worked.as_ref().is_none_or(|(of, _)| *of != read) {
            self.worked = Some((read, Shared::default()));
        }
        self.worked
            .as_ref()
            .map(|(_, it)| it.clone())
            .unwrap_or_default()
    }
}

impl ModelView {
    /// Whether some are on their way: the model with them is another one.
    pub(super) fn is_with_zones_soon(&self) -> bool {
        self.zoning.putting.is_some()
    }

    /// Puts on a model that is about to be shown the zones of what it wears. Whether there are some: it then
    /// comes with them, and not as it was opened first.
    pub(super) fn has_zones_first(&mut self, model: &Model, cx: &mut Context<Self>) -> bool {
        // Those of a hand that goes on come once it rests, as the exact light does.
        if model.read.is_none() || self.is_setting_moved() {
            return false;
        }
        let worn = self.trials.variants.worn(&model.file);
        let wanted = Wanted::of(self.trials.of(&worn));
        if wanted.is_empty() {
            return false;
        }
        self.put_zones(model.clone(), wanted, cx);
        true
    }

    /// Whether another model than the one that is shown was read, and is about to be there.
    pub fn is_another_coming(&self) -> bool {
        let read = self.shown.as_ref().map(Model::read_id);
        let putting = self.zoning.putting.as_ref();
        self.coming.is_some()
            || self.after.is_some()
            || putting.is_some_and(|putting| Some(putting.read) != read)
    }

    fn put_zones(&mut self, model: Model, wanted: Wanted, cx: &mut Context<Self>) {
        let (read, asked) = (model.read_id(), wanted.clone());
        let worked = self.zoning.worked(read);
        let is_wanted = Wish::default();
        let still = is_wanted.clone();
        let put = cx.background_spawn(async move {
            zoned::put(&model, wanted, &worked, &|| still.is_there())
        });
        let task = cx.spawn(async move |view, cx| {
            let model = put.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.zoning.putting = None;
                if let Some(model) = model {
                    view.comes_with_zones(model, cx);
                }
            });
        });
        self.zoning.putting = Some(Putting {
            read,
            wanted: asked,
            _way: Way::new(is_wanted, task),
        });
    }

    fn comes_with_zones(&mut self, model: Model, cx: &mut Context<Self>) {
        self.coming = Some(Coming {
            model,
            is_last: true,
        });
        self.advance(cx);
        cx.notify();
    }

    /// Asks for the zones that the changes say now, if the model has others.
    pub(super) fn settle_zones(&mut self, cx: &mut Context<Self>) {
        self.settle_choosing(cx);
        let is_other = self.waiting.is_some() || self.coming.is_some() || self.next.is_some();
        let shown = self.shown.as_ref().filter(|shown| shown.read.is_some());
        let Some(shown) = shown.filter(|_| !is_other && !self.is_setting_moved()) else {
            return;
        };
        let read = shown.read_id();
        let putting = self.zoning.putting.as_ref();
        // The file was read again: that one is about to be there.
        if putting.is_some_and(|putting| putting.read != read) {
            return;
        }
        let (wanted, there) = (Wanted::of(self.trials.seen()), shown.wanted());
        if wanted == there {
            self.zoning.putting = None;
            self.has_its_zones(cx);
            return;
        }
        if putting.is_some_and(|putting| putting.wanted == wanted) {
            return;
        }
        self.zoning.is_worn_still |= wanted.is_renamed(&there);
        let shown = shown.clone();
        if !wanted.is_empty() {
            self.put_zones(shown, wanted, cx);
        } else if let Some(model) = shown.as_read() {
            self.zoning.putting = None;
            self.comes_with_zones(model, cx);
        }
    }

    /// The model has the zones that its changes say. The last one that was made is chosen.
    pub(super) fn has_its_zones(&mut self, cx: &mut Context<Self>) {
        self.zoning.is_worn_still = false;
        let Some(zone) = self.zoning.awaited.take() else {
            return;
        };
        self.drop_mask();
        let row = self.parts.tree().places().get(&zone).copied();
        if let Some(row) = row {
            self.parts.choose_all(&[row]);
            self.chose(cx);
        }
    }

    /// What was not found of the zones of the model that is shown.
    pub(super) fn unfound(&self) -> &[Unfound] {
        let zones = self.shown.as_ref().and_then(|shown| shown.zones.as_ref());
        zones.map_or(&[], |zones| &zones.unfound)
    }

    /// The zone that is chosen, alone.
    pub(super) fn chosen_zone(&self) -> Option<&Target> {
        let [row] = self.parts.chosen() else {
            return None;
        };
        let part = self.parts.tree().get(*row)?;
        part.is_zone().then_some(&part.target)
    }

    /// Asks for another name of the zone that is chosen. Whether there is one.
    pub(super) fn name_zone(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(zone) = self.chosen_zone().cloned() else {
            return false;
        };
        // What the field gives the keyboard back to.
        self.panel.focus(window, cx);
        self.zoning.naming = Some(zone);
        cx.notify();
        true
    }

    /// What names a zone in its row.
    pub(super) fn zone_field(&self, row: usize, cx: &mut Context<Self>) -> Option<Rename> {
        let part = self.parts.tree().get(row).filter(|part| part.is_zone())?;
        let is_named = self.zoning.naming.as_ref() == Some(&part.target);
        let (naming, keeping, zone) = (cx.weak_entity(), cx.weak_entity(), part.target.clone());
        Some(Rename::new(
            is_named,
            move |is_typed, window, cx| {
                // The view may be closed.
                let _ = naming.update(cx, |view, cx| {
                    if is_typed {
                        view.choose_part(row, How::Alone, cx);
                        view.name_zone(window, cx);
                    } else {
                        view.zoning.naming = None;
                        cx.notify();
                    }
                });
            },
            move |name, _, cx| {
                let named = keeping.update(cx, |view, cx| view.zone_named(&zone, &name, cx));
                named.unwrap_or(Ok(()))
            },
        ))
    }

    /// The name that was typed. Why it cannot be this one, if it cannot.
    fn zone_named(
        &mut self,
        zone: &Target,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let Target::Zone {
            object,
            zone: before,
        } = zone
        else {
            return Ok(());
        };
        let name = name.trim();
        // It is called what it was.
        if name.is_empty() || name == before {
            return Ok(());
        }
        if !is_zone_name(name) {
            return Err(NOT_A_NAME.into());
        }
        if self.names_in(object).iter().any(|other| other == name) {
            return Err(format!("{} is there already.", shown(name)).into());
        }
        self.trials.rename_zone(zone, name);
        self.zoning.awaited = Some(Target::Zone {
            object: object.clone(),
            zone: name.to_owned(),
        });
        cx.notify();
        Ok(())
    }

    /// The names that a new zone of an object cannot have: those of its zones, and of its other parts.
    pub(super) fn names_in(&self, object: &str) -> Vec<String> {
        let (mut names, _) = self.trials.zones_of(object);
        let parts = self.shown.iter().flat_map(|shown| &shown.facts.parts);
        let inside = parts.filter(|part| part.parent.as_deref() == Some(object));
        names.extend(inside.map(|part| part.name.clone()));
        names
    }

    /// Takes the zone that is chosen away, with all that is set on it. What it was on is chosen. Whether there
    /// was one.
    pub(super) fn remove_zone(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(zone) = self.chosen_zone().cloned() else {
            return false;
        };
        self.parts.widen();
        self.chose_by_hand(cx);
        self.trials.put_zone(&zone, None);
        cx.notify();
        true
    }

    /// Lets go of the mask that is over the picture, once nothing is chosen with it any more.
    pub(super) fn drop_mask(&mut self) {
        if let (Some(shown), Some(card)) = (&self.shown, &mut self.card)
            && card.has_draft(shown.id())
        {
            card.draft(shown.id(), None);
        }
    }
}
