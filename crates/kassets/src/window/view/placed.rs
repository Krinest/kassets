//! The settings of the occurrences that are chosen, as they were placed: read, not changed. Their script
//! is opened with these values by `Open as placed`, tried as a hand would.

use std::path::PathBuf;

use gpui_design_system::{Tooltip, Type, hoverable, palette};
use gpui_kit::{
    Context, EventEmitter, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use kassets_core::changes::Given;
use kassets_core::declared::Setting;
use kassets_core::made_of::ValueFrom;

use super::ModelView;
use super::changing::colour_of;
use super::sections::{Drawn, Section};
use super::setting::{self, IDLE, LABEL, SIDE};
use crate::output::shown;
use crate::window::parts::{Placed, PlacedValue};
use crate::window::settings::{ends, said, title};

/// The height of the line of a setting.
const LINE: f32 = 24.0;

/// The script of an occurrence is asked for, in its own tab, with the values it was placed with.
pub struct OpenPlaced {
    pub script: PathBuf,
    /// The variant it was given, by the name of its file: it is worn.
    pub variant: Option<SharedString>,
    /// Each setting of the script, with the value to try. None leaves it to what is worn.
    pub values: Vec<(String, Option<Given>)>,
    /// What the occurrence is called.
    pub name: SharedString,
}

impl EventEmitter<OpenPlaced> for ModelView {}

impl ModelView {
    /// `Settings`, for the occurrences that are chosen: each setting of their script with its value, and
    /// where it comes from.
    pub(super) fn placed_section(&mut self, placed: &Placed, cx: &mut Context<Self>) -> Drawn {
        let colors = palette(cx);
        // The line that gave them is gone to, as `<>` does.
        let can_go = self.lines_button(cx).is_some();
        let note = div()
            .id("placed-note")
            .role(Role::Label)
            .aria_label(SharedString::from(note_of(placed)))
            .px(px(SIDE))
            .pt(px(4.0))
            .pb(px(2.0))
            .text_size(px(11.5))
            .line_height(px(16.0))
            .text_color(colors.mute)
            .child(note_of(placed))
            .test_support();
        let mut body = div().flex().flex_col().pb(px(8.0)).child(note);
        let mut group = None;
        for (setting, value) in placed.settings.iter().zip(&placed.values) {
            let its = setting.group.as_ref();
            if its != group {
                group = its;
                let name = shown(its.map_or("", |it| it));
                body = body.child(setting::group(name.into(), cx));
            }
            body = body.child(self.placed_line(setting, value, placed, can_go, cx));
        }
        let what = SharedString::from(format!("Settings of {}, read only", placed.source));
        Drawn {
            section: Section::Placed,
            note: Some(("read only".into(), 1.0)),
            label: Some(what),
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::Placed, cx),
            body: body.into_any_element(),
        }
    }

    /// A setting, its value, and where the value comes from. The keyboard stops on each, as on the lines
    /// of `Made of`.
    fn placed_line(
        &self,
        setting: &Setting,
        value: &PlacedValue,
        placed: &Placed,
        can_go: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let id = |part: &str| SharedString::from(format!("placed-{}{part}", setting.name));
        let name = title(&setting.name);
        let words = words_of(setting, value);
        let swatch = match (&value.low, value.is_alike) {
            (Given::Word(word), true) => setting.colours.get(word).copied(),
            _ => None,
        };
        let swatch = swatch.map(|tint| {
            let square = div().flex_none().size(px(10.0)).rounded(px(3.0));
            square
                .bg(colour_of(tint))
                .border_1()
                .border_color(colors.line)
        });
        let by = &placed.by;
        let from = match value.from {
            Some(ValueFrom::Given) => format!("given by {by}"),
            Some(ValueFrom::Variant) => format!("from {}", variant_of(placed)),
            Some(ValueFrom::Script) => "as written".to_owned(),
            None => "not all alike".to_owned(),
        };
        let mut label = format!("{name}, {words}, {from}");
        if !value.is_read {
            label.push_str(", changes nothing for now");
        }
        // What was given or comes from a variant is what tells it from its script.
        let ink = match value.from {
            Some(ValueFrom::Given | ValueFrom::Variant) => colors.text,
            _ => colors.mute,
        };
        let beside = match value.from {
            Some(ValueFrom::Given) if can_go => {
                let what = SharedString::from(format!("Given by {by}: its line"));
                let tip = what.clone();
                let link = div()
                    .id(id("-from"))
                    .role(Role::Button)
                    .aria_label(what)
                    .tab_index(0)
                    .tooltip(move |_, cx| Tooltip::view(tip.clone(), cx))
                    .px(px(4.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .underline()
                    .focus_visible(|link| link.bg(colors.hover))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.turn_side(true, false, window, cx);
                        view.goes_to_part();
                    }))
                    .child("assembly");
                let link = hoverable(link, move |link, hover| {
                    link.bg(colors.hover.opacity(hover))
                });
                Some(link.into_any_element())
            }
            Some(ValueFrom::Given) => Some(SharedString::from("assembly").into_any_element()),
            Some(ValueFrom::Variant) => Some(variant_of(placed).into_any_element()),
            Some(ValueFrom::Script) => None,
            None => Some(SharedString::from("not all alike").into_any_element()),
        };
        let tip = (!value.is_read).then(|| {
            let why = format!("{name}\nIt changes nothing with the others as they are.");
            SharedString::from(why)
        });
        let line = div()
            .id(id(""))
            .role(Role::Label)
            .aria_label(SharedString::from(label))
            .tab_index(0)
            .focus_visible(|line| line.bg(colors.hover))
            .flex()
            .items_center()
            .gap(px(8.0))
            .min_h(px(LINE))
            .px(px(SIDE))
            .text_size(px(12.0))
            .opacity(if value.is_read { 1.0 } else { IDLE })
            .child(
                div()
                    .flex_none()
                    .w(px(LABEL))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(colors.mute)
                    .child(name),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(ink)
                    .children(swatch)
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .mono(11.5)
                            .child(words),
                    ),
            )
            .children(beside.map(|beside| {
                let place = div().flex_none().max_w(px(96.0)).overflow_hidden();
                let place = place.whitespace_nowrap().text_ellipsis();
                place
                    .text_size(px(11.5))
                    .text_color(colors.faint)
                    .child(beside)
            }));
        match tip {
            Some(tip) => line.tooltip(move |_, cx| Tooltip::view(tip.clone(), cx)),
            None => line,
        }
        .test_support()
    }

    /// Opens the script of the occurrence that is chosen, and tries on it the values it was placed with.
    pub(super) fn open_placed(&mut self, cx: &mut Context<Self>) {
        let (parts, folder) = (&self.parts, &self.folder);
        let (Some(source), Some(with), Some(folder)) = (parts.source(), parts.made_with(), folder)
        else {
            return;
        };
        if source.line.is_some() || source.is_file {
            return;
        }
        let has_variant = source.variant.is_some();
        let values = with.settings.iter().zip(&with.values);
        let values = values.map(|(setting, made)| {
            let value = match made.from {
                ValueFrom::Script => None,
                // Its script says the same, and nothing is under it.
                ValueFrom::Given if !has_variant && setting.is_as_written(&made.value) => None,
                ValueFrom::Given | ValueFrom::Variant => Some(made.value.clone()),
            };
            (setting.name.clone(), value)
        });
        let asked = OpenPlaced {
            script: folder.root().join(&source.script),
            variant: source.variant.clone(),
            values: values.collect(),
            name: self.panel.said().name,
        };
        cx.emit(asked);
    }

    /// The values of an occurrence are tried on the model that is shown, in one step.
    pub fn try_placed(&mut self, values: Vec<(String, Option<Given>)>, cx: &mut Context<Self>) {
        if let Some(settings) = self.shown.as_ref().map(|shown| shown.settings.clone()) {
            self.trials.choose_all(&settings.chosen, values.into_iter());
            cx.notify();
        }
    }
}

/// The value, both ends of the numbers that are not alike, or that they are not.
fn words_of(setting: &Setting, value: &PlacedValue) -> SharedString {
    match (&value.low, &value.high) {
        _ if value.is_alike => said(setting, &value.low),
        (Given::Number(low), Given::Number(high)) => ends(setting, *low, *high),
        _ => "Mixed".into(),
    }
}

fn variant_of(placed: &Placed) -> SharedString {
    placed.variant.clone().unwrap_or("its variant".into())
}

/// What sums them up: where the values come from, or that several differ.
fn note_of(placed: &Placed) -> String {
    let values = &placed.values;
    if placed.count > 1 && values.iter().any(|value| !value.is_alike) {
        return format!(
            "Of {}. Where they differ, both ends are shown.",
            placed.count
        );
    }
    let count = |from| values.iter().filter(|it| it.from == Some(from)).count();
    let (given, variant) = (count(ValueFrom::Given), count(ValueFrom::Variant));
    let mut bits = Vec::new();
    if given > 0 {
        bits.push(format!("{given} given by {}", placed.by));
    }
    if variant > 0 {
        bits.push(format!("{variant} from {}", variant_of(placed)));
    }
    if count(ValueFrom::Script) > 0 {
        bits.push(match bits.is_empty() {
            true => format!("all as {} writes them", placed.source),
            false => "the others as written".to_owned(),
        });
    }
    if bits.is_empty() {
        bits.push("not all from the same place".to_owned());
    }
    let all = bits.join(", ");
    let mut letters = all.chars();
    let first = letters.next().map(|it| it.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kassets_core::declared::SettingKind;

    use super::*;

    fn length(name: &str) -> Setting {
        Setting {
            name: name.to_owned(),
            kind: SettingKind::Length { min: 0.2, max: 2.0 },
            written: Given::Number(0.4),
            group: None,
            note: None,
            colours: Default::default(),
        }
    }

    fn value(low: f64, high: f64, from: Option<ValueFrom>) -> PlacedValue {
        PlacedValue {
            low: Given::Number(low),
            high: Given::Number(high),
            is_alike: low == high,
            is_read: true,
            from,
        }
    }

    fn placed(values: Vec<PlacedValue>, count: usize) -> Placed {
        Placed {
            settings: Arc::from([length("width"), length("length")]),
            values,
            source: "tray.kasset".into(),
            by: "room.kasset".into(),
            variant: Some("narrow".into()),
            count,
        }
    }

    #[test]
    fn a_note_sums_up_where_the_values_come_from() {
        let given = Some(ValueFrom::Given);
        let all = placed(
            vec![
                value(1.2, 1.2, given),
                value(0.6, 0.6, Some(ValueFrom::Variant)),
            ],
            1,
        );
        assert_eq!(note_of(&all), "1 given by room.kasset, 1 from narrow.");
        let written = Some(ValueFrom::Script);
        let all = placed(vec![value(0.4, 0.4, written), value(0.4, 0.4, written)], 1);
        assert_eq!(note_of(&all), "All as tray.kasset writes them.");
        let all = placed(vec![value(1.2, 1.5, given), value(0.4, 0.4, written)], 2);
        assert_eq!(
            note_of(&all),
            "Of 2. Where they differ, both ends are shown."
        );
        assert_eq!(
            words_of(&length("width"), &all.values[0]).as_ref(),
            "1.20–1.50 m"
        );
    }
}
