//! From a part to the lines that made it, and from a line to the parts it makes. The lines are those of
//! the texts that ran: where another text is shown since, nothing is said until the next run.

use std::path::{Path, PathBuf};

use gpui_design_system::{Button, Icon};
use gpui_kit::{App, Context, Focusable, Window};
use kassets_core::unsaved::number_of;
use kassets_render::PieceKey;
use kassets_script::Line;

use super::super::ModelView;

/// What the marks were last made of: the model, what is chosen of it, and the script that is shown with
/// whether its text is the one that ran.
type Of = (u64, Vec<usize>, PathBuf, bool);

#[derive(Default)]
pub struct Leading {
    /// A part was chosen by hand: the text still has to go to its first line.
    pub goes: bool,
    /// The line to go to instead, that of one of its shapes.
    to: Option<Line>,
    of: Option<Of>,
    /// The line of the caret, in a script and for a model, and what it makes.
    caret: Option<((u64, PathBuf, usize), Vec<PieceKey>)>,
}

impl ModelView {
    /// The text goes to the line of the part that is chosen, once it is the text that ran.
    pub fn goes_to_part(&mut self) {
        self.scripting.leading.goes = true;
        self.scripting.leading.to = None;
    }

    /// The same, to the line that made one of the shapes of the part.
    pub fn goes_to_shape(&mut self, line: Line) {
        self.scripting.leading.goes = true;
        self.scripting.leading.to = Some(line);
    }

    /// Whether the text that is shown of a script is the one that the model comes from.
    fn is_as_run(&mut self, script: &Path, cx: &App) -> bool {
        let Some(shown) = &self.shown else {
            return false;
        };
        let scripting = &mut self.scripting;
        // It is not read again at each key.
        if scripting.typing.is_resting(script) {
            return false;
        }
        let Some(sheet) = scripting.sheets.get_mut(script) else {
            return false;
        };
        let Some(editor) = &sheet.editor else {
            return false;
        };
        let number = &mut sheet.number;
        let number = number.get_or_insert_with(|| number_of(&editor.read(cx).text(cx)));
        shown.lines.is_right(script, number)
    }

    /// Shows the script where the part that was chosen was made, when the one that is shown has no
    /// line of it.
    pub(super) fn turn_to_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The tabs may be those of the model before.
        if !self.scripting.leading.goes || self.scripting.is_reading {
            return;
        }
        let (Some(shown), Some(on)) = (&self.shown, self.parts.on()) else {
            self.scripting.leading.goes = false;
            return;
        };
        let lines = shown.lines.clone();
        let made = match self.scripting.leading.to {
            Some(to) => vec![to],
            None => self.parts.tree().lines_of(on, &lines),
        };
        let is_here = |script: &PathBuf| made.iter().any(|line| lines.is_of(*line, script));
        if self.scripting.path().is_some_and(is_here) {
            return;
        }
        let first = made.first();
        let tab = first.and_then(|first| {
            let mut tabs = self.scripting.tabs.iter();
            tabs.position(|tab| lines.is_of(*first, tab))
        });
        match tab {
            Some(tab) => self.choose_script(tab, window, cx),
            None => self.scripting.leading.goes = false,
        }
    }

    /// Marks the lines of what is chosen in the text that is shown, and goes to the first one when a
    /// hand chose it.
    pub(super) fn settle_lines(&mut self, cx: &mut Context<Self>) {
        let Some(script) = self.scripting.path().cloned() else {
            return;
        };
        let is_right = self.is_as_run(&script, cx);
        let Some(shown) = &self.shown else { return };
        let of: Of = (
            shown.id(),
            self.parts.chosen().to_vec(),
            script.clone(),
            is_right,
        );
        let is_known = self.scripting.leading.of.as_ref() == Some(&of);
        if is_known && !self.scripting.leading.goes {
            return;
        }
        // The one that is on first: it is gone to.
        let lines = shown.lines.clone();
        let tree = self.parts.tree();
        let chosen = self.parts.chosen().iter().rev();
        let made = chosen.flat_map(|part| tree.lines_of(*part, &lines));
        let made = made.filter(|line| is_right && lines.is_of(*line, &script));
        let led: Vec<usize> = made.map(|line| line.line as usize).collect();
        let first = led.first().copied();
        self.scripting.leading.of = Some(of);
        let Some(sheet) = self.scripting.sheets.get_mut(&script) else {
            return;
        };
        if sheet.led != led {
            sheet.led = led;
            self.mark_lines(&script, cx);
        }
        if self.scripting.leading.goes
            && is_right
            && let Some(editor) = self.scripting.editor().cloned()
        {
            self.scripting.leading.goes = false;
            let to = self.scripting.leading.to.take();
            let to = to.filter(|to| lines.is_of(*to, &script));
            if let Some(line) = to.map(|to| to.line as usize).or(first) {
                editor.update(cx, |editor, cx| editor.go_to_line(line, cx));
            }
        }
    }

    /// Finds what the line of the caret makes, while the keyboard is in the text. Whether there is some.
    pub(in crate::window::view) fn point_from_text(&mut self, window: &Window, cx: &App) -> bool {
        if !(self.has_panel() && self.is_script_side()) {
            return false;
        }
        let Some(script) = self.scripting.path().cloned() else {
            return false;
        };
        let Some(editor) = self.scripting.editor() else {
            return false;
        };
        if !editor.focus_handle(cx).contains_focused(window, cx) {
            return false;
        }
        let line = editor.read(cx).line(cx);
        if !self.is_as_run(&script, cx) {
            return false;
        }
        let Some(shown) = &self.shown else {
            return false;
        };
        let of = (shown.id(), script, line);
        let caret = &mut self.scripting.leading.caret;
        if caret.as_ref().is_none_or(|(known, _)| *known != of) {
            let tree = self.parts.tree();
            let made = tree.made_by(&of.1, u32::try_from(line).unwrap_or(0), &shown.lines);
            *caret = Some((of, made));
        }
        let made = caret.as_ref().map(|(_, made)| made);
        let Some(made) = made.filter(|made| !made.is_empty()) else {
            return false;
        };
        self.pointed.0.clone_from(made);
        true
    }

    /// Whether a script says where a row of the list was made.
    pub(in crate::window::view) fn has_lines(&self, row: usize) -> bool {
        let shown = self.shown.as_ref().filter(|_| self.scripting.has_script());
        let made = shown.map(|shown| self.parts.tree().lines_of(row, &shown.lines));
        made.is_some_and(|made| !made.is_empty())
    }

    /// From a part to its lines, in the text. The whole model has none of its own.
    pub(in crate::window::view) fn lines_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let has_lines = !self.shown.as_ref()?.lines.scripts().is_empty();
        (has_lines && self.scripting.has_script()).then(|| {
            let what = "Its lines in the script";
            Button::icon("part-lines", Icon::Lucide("code"), what).on_click(cx.listener(
                |view, _, window, cx| {
                    view.turn_side(true, false, window, cx);
                    view.goes_to_part();
                },
            ))
        })
    }

    /// The marked lines of the text that is shown.
    #[cfg(test)]
    pub fn led(&self) -> Vec<usize> {
        let sheet = (self.scripting.path()).and_then(|path| self.scripting.sheets.get(path));
        sheet.map(|sheet| sheet.led.clone()).unwrap_or_default()
    }

    /// What the line of the caret outlines.
    #[cfg(test)]
    pub fn outlined_from_text(&self) -> Vec<PieceKey> {
        match self.pointed.1 > 0.0 {
            true => self.pointed.0.clone(),
            false => Vec::new(),
        }
    }
}
