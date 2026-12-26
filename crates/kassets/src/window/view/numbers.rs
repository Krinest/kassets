//! The numbers of the model that is shown, under its controls when it is chosen whole. They are
//! those of `ka inspect`, and those over a limit of the project have what they may be beside them.

use gpui_design_system::{Type, palette};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use kassets_core::limits::Kind;

use super::ModelView;
use crate::output::bytes;

const LINE: f32 = 18.0;
/// The width of a name.
const LABEL: f32 = 76.0;

impl ModelView {
    /// None for a part.
    pub(super) fn numbers(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.panel.said().of?;
        let shown = self.shown.as_ref()?;
        let facts = &shown.facts;
        // As `ka inspect` counts it: without the zones.
        let memory = match &shown.read {
            Some(read) => read.prepared.on_card(),
            None => (*shown.ready).as_ref().on_card(),
        };
        let missing = facts.textures.iter().filter(|it| it.source == "missing");
        let textures = match (facts.textures.len(), missing.count()) {
            (0, _) => "None".to_owned(),
            (all, 0) => all.to_string(),
            (all, missing) => format!("{all}, {missing} missing"),
        };
        let memory_said = bytes(memory.shapes + memory.textures);
        let of_textures = format!("{} of them for the textures", bytes(memory.textures));
        let rows = [
            (Kind::Triangles, "Triangles", facts.triangles.to_string()),
            (Kind::Parts, "Parts", facts.parts.len().to_string()),
            (
                Kind::Materials,
                "Materials",
                facts.materials.len().to_string(),
            ),
            (Kind::Textures, "Textures", textures),
            (Kind::MemoryMb, "Memory", memory_said),
        ];
        let colors = palette(cx);
        let over = self.knowing.over();
        let rows = rows.map(|(kind, name, number)| {
            let most = over.get(&kind);
            let ink = most.map_or(colors.text, |_| colors.fail);
            let number = match most {
                Some(most) => format!("{number}, {most}"),
                None => number,
            };
            let id = format!("model-{}", name.to_lowercase());
            div()
                .id(SharedString::from(id))
                .role(Role::Label)
                .aria_label(format!("{name}: {number}"))
                .flex()
                .h(px(LINE))
                .items_center()
                .child(
                    div()
                        .flex_none()
                        .w(px(LABEL))
                        .text_size(px(12.0))
                        .text_color(colors.mute)
                        .child(name),
                )
                .child(div().mono(11.5).text_color(ink).child(number))
                .test_support()
        });
        let of_textures = div()
            .h(px(LINE))
            .pl(px(LABEL))
            .text_size(px(11.5))
            .text_color(colors.faint)
            .child(of_textures);
        let numbers = div().flex_none().px(px(14.0)).pb(px(10.0));
        Some(numbers.children(rows).child(of_textures))
    }
}
