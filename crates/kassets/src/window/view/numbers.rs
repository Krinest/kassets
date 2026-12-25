//! The numbers of the model that is shown, under its name when it is chosen whole. They are those of
//! `ka inspect`.

use gpui_design_system::{Type, palette};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};

use super::ModelView;
use crate::output::bytes;

/// Of a line, and of the room over the first one.
const LINE: f32 = 18.0;
const OVER: f32 = 5.0;
/// Its lines: one for each number, and the share of the textures.
const LINES: f32 = 6.0;
/// The width of a name.
const LABEL: f32 = 76.0;

impl ModelView {
    /// What they take of the height of what is chosen.
    pub(super) fn numbers_height(&self) -> f32 {
        match self.panel.said().of {
            Some(_) => OVER + LINES * LINE,
            None => 0.0,
        }
    }

    /// None for a part.
    pub(super) fn numbers(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.panel.said().of?;
        let shown = self.shown.as_ref()?;
        let facts = &shown.facts;
        let memory = (*shown.ready).as_ref().on_card();
        let missing = facts.textures.iter().filter(|it| it.source == "missing");
        let textures = match (facts.textures.len(), missing.count()) {
            (0, _) => "None".to_owned(),
            (all, 0) => all.to_string(),
            (all, missing) => format!("{all}, {missing} missing"),
        };
        let memory_said = bytes(memory.shapes + memory.textures);
        let of_textures = format!("{} of them for the textures", bytes(memory.textures));
        let rows = [
            ("Triangles", facts.triangles.to_string()),
            ("Parts", shown.parts.count().to_string()),
            ("Materials", facts.materials.len().to_string()),
            ("Textures", textures),
            ("Memory", memory_said),
        ];
        let colors = palette(cx);
        let rows = rows.map(|(name, number)| {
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
                .child(div().mono(11.5).text_color(colors.text).child(number))
                .test_support()
        });
        let of_textures = div()
            .h(px(LINE))
            .pl(px(LABEL))
            .text_size(px(11.5))
            .text_color(colors.faint)
            .child(of_textures);
        Some(div().pt(px(OVER)).children(rows).child(of_textures))
    }
}
