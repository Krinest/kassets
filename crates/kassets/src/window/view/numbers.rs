//! The numbers of the model that is shown, under its controls when it is chosen whole. They are
//! those of `ka inspect`, and those over a limit of the project have what they may be beside them.

use gpui_design_system::{Segmented, Tooltip, Type, palette};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::limits::Kind;
use kassets_core::solids::{Detail, grouped};

use super::{ModelView, sections};
use crate::output::bytes;

const LINE: f32 = 18.0;
/// The width of a name.
const LABEL: f32 = 76.0;

/// What `Detail` changes, which its name does not say.
const OF_DETAIL: &str = "How finely round shapes are made. Light has fewer triangles, and small things may be \
    left out. Materials and settings are the same.";

impl ModelView {
    /// None for a part.
    pub(super) fn numbers(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        self.panel.said().of?;
        let shown = self.shown.as_ref()?;
        let facts = &shown.facts;
        // As `ka inspect` counts it: without the zones.
        let memory = match &shown.read {
            Some(read) => read.prepared.on_card(),
            None => (*shown.ready).as_ref().on_card(),
        };
        let count = |count: usize| grouped(count as u64);
        let missing = facts.textures.iter().filter(|it| it.source == "missing");
        let textures = match (facts.textures.len(), missing.count()) {
            (0, _) => "None".to_owned(),
            (all, 0) => count(all),
            (all, missing) => format!("{}, {} missing", count(all), count(missing)),
        };
        let memory_said = bytes(memory.shapes + memory.textures);
        let of_textures = format!("{} of them for the textures", bytes(memory.textures));
        let over = self.knowing.over();
        // Each number with what it may be, when it is over it.
        let judged = |kind: Kind, number: String| (number, over.get(&kind));
        let drawn = count(facts.triangles);
        let triangles = if let Some((drawn, pieces)) = self.pieces_counted() {
            // In its pieces, as `ka render --broken` draws it: the limits are those of the model.
            let pieces = format!("{} pieces", count(pieces));
            vec![(format!("{} drawn", count(drawn)), None), (pieces, None)]
        } else if facts.unique_triangles == facts.triangles {
            // It is both numbers: the limit of either is its own.
            let most = over.get(&Kind::Triangles);
            vec![(drawn, most.or_else(|| over.get(&Kind::UniqueTriangles)))]
        } else {
            let unique = count(facts.unique_triangles);
            vec![
                judged(Kind::Triangles, format!("{drawn} drawn")),
                judged(Kind::UniqueTriangles, format!("{unique} unique")),
            ]
        };
        let (parts, materials) = (count(facts.parts.len()), count(facts.materials.len()));
        let rows = [
            ("Triangles", triangles),
            ("Parts", vec![judged(Kind::Parts, parts)]),
            ("Materials", vec![judged(Kind::Materials, materials)]),
            ("Textures", vec![judged(Kind::Textures, textures)]),
            ("Memory", vec![judged(Kind::MemoryMb, memory_said)]),
        ];
        let colors = palette(cx);
        let rows = rows.map(|(name, numbers)| {
            let numbers = numbers.into_iter().map(|(number, most)| match most {
                Some(most) => (format!("{number}, {most}"), colors.fail),
                None => (number, colors.text),
            });
            let (numbers, inks): (Vec<String>, Vec<_>) = numbers.unzip();
            let said = numbers.join(", ");
            // One under the other: side by side with their limits, they would not hold in the panel.
            let lines = numbers.into_iter().zip(inks);
            let lines = lines.map(|(number, ink)| {
                let line = div().mono(11.5).line_height(px(LINE));
                line.text_color(ink).child(number)
            });
            let id = format!("model-{}", name.to_lowercase());
            div()
                .id(SharedString::from(id))
                .role(Role::Label)
                .aria_label(format!("{name}: {said}"))
                .flex()
                .items_start()
                .child(
                    div()
                        .flex_none()
                        .w(px(LABEL))
                        .text_size(px(12.0))
                        .line_height(px(LINE))
                        .text_color(colors.mute)
                        .child(name),
                )
                .child(div().flex_1().min_w_0().children(lines))
                .test_support()
        });
        let of_textures = div()
            .h(px(LINE))
            .pl(px(LABEL))
            .text_size(px(11.5))
            .text_color(colors.faint)
            .child(of_textures);
        let mut rows = rows.into_iter();
        let triangles = rows.next();
        let detail = self.scripting.has_script();
        let detail =
            detail.then(|| sections::holds("model-detail", self.detail_row(cx), window, cx));
        let numbers = div().flex_none().px(px(14.0)).pb(px(10.0));
        let numbers = numbers.children(triangles).children(detail);
        Some(numbers.children(rows).child(of_textures))
    }

    /// Beside the triangles, whose number it changes. It is of no trial.
    fn detail_row(&self, cx: &mut Context<Self>) -> Div {
        const ALL: [Detail; 2] = [Detail::Fine, Detail::Light];
        let at = ALL.iter().position(|it| *it == self.detail());
        let words = [("fine", "Fine"), ("light", "Light")];
        let view = cx.weak_entity();
        let choice = Segmented::new("model-detail", "Detail", words, at.unwrap_or_default())
            .on_choose(move |at, _, cx| {
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.choose_detail(ALL[at], cx));
            });
        div()
            .flex()
            .items_center()
            .py(px(4.0))
            .child(
                div()
                    .id("model-detail-name")
                    .flex_none()
                    .w(px(LABEL))
                    .text_size(px(12.0))
                    .text_color(palette(cx).mute)
                    .tooltip(|_, cx| Tooltip::view(OF_DETAIL.into(), cx))
                    .child("Detail"),
            )
            .child(choice)
    }
}
