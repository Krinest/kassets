//! The settings that are tried, once the text of their script says them. The text is changed in the
//! window and is then not saved: no file is written for it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, EventEmitter, SharedString, Window};
use kassets_core::changes::{Choices, Given};
use kassets_core::solids::Detail;
use kassets_render::With;

use super::super::ModelView;
use crate::window::variants::Of;

/// `Write them in the script`.
pub struct WriteSettings;

impl EventEmitter<WriteSettings> for ModelView {}

/// A text that says what was tried, and what it takes the place of.
#[derive(Clone, Debug)]
pub struct Inscription {
    /// The model, from the opened folder.
    pub file: SharedString,
    /// Its script, by its real path.
    pub script: PathBuf,
    /// What the file of the script holds.
    pub disk: Arc<str>,
    /// The text that was shown, and the one to show.
    pub before: Arc<str>,
    pub after: Arc<str>,
    /// The settings that it says, as they were tried.
    pub settings: Vec<(String, Given)>,
}

impl ModelView {
    /// What is tried on the settings of the model that is shown, with the texts it is made with.
    /// None for another model, and when a variant is worn: its settings are its own.
    pub fn to_inscribe(&self, file: &SharedString) -> Option<With> {
        let is_plain = self.trials.worn()? == Of::opened(file);
        let kept: Choices = self.trials.choices();
        (is_plain && !kept.is_empty()).then(|| With {
            kept,
            detail: Detail::Fine,
            typed: self.typed(),
            ..With::default()
        })
    }

    /// The text says the settings, which are tried no more, and it is shown where it changed.
    pub fn inscribe(&mut self, done: &Inscription, window: &mut Window, cx: &mut Context<Self>) {
        let disk = Ok(done.disk.clone());
        self.take_text(done.script.clone(), disk, window, cx);
        if !self.replace_text(&done.script, &done.after, window, cx) {
            return;
        }
        let settings = done.settings.iter().map(|(name, _)| (name.clone(), None));
        self.hold_settings(|view| view.say_settings(settings));
        if let Some(of) = &self.scripting.of {
            let of = of.path.clone();
            self.scripting.left.insert(of, done.script.clone());
        }
        self.turn_side(true, true, window, cx);
        let mut lines = done.before.lines().zip(done.after.lines());
        let line = lines.position(|(before, after)| before != after);
        let sheet = self.scripting.sheets.get(&done.script);
        if let (Some(line), Some(editor)) = (line, sheet.and_then(|sheet| sheet.editor.clone())) {
            editor.update(cx, |editor, cx| editor.go_to_line(line + 1, cx));
        }
    }

    /// The text is as before, and the settings are tried again. False when something else was done
    /// since, and nothing is changed.
    pub fn uninscribe(
        &mut self,
        done: &Inscription,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.take_all_typed(cx);
        let sheet = self.scripting.sheets.get(&done.script);
        let editor = sheet.and_then(|sheet| sheet.editor.as_ref());
        let is_there = editor.is_some_and(|editor| *editor.read(cx).text(cx) == *done.after);
        if !is_there || self.trials.worn() != Some(Of::opened(&done.file)) {
            return false;
        }
        self.replace_text(&done.script, &done.before, window, cx);
        let settings = done.settings.iter().cloned();
        self.say_settings(settings.map(|(name, value)| (name, Some(value))));
        true
    }

    /// Puts another text in an editor, as one step of its history. Whether there is one.
    fn replace_text(
        &mut self,
        script: &Path,
        text: &Arc<str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.open_editor(script, window, cx);
        let Some(sheet) = self.scripting.sheets.get_mut(script) else {
            return false;
        };
        let Some(editor) = sheet.editor.clone() else {
            return false;
        };
        sheet.is_touched = true;
        sheet.number = None;
        let text = SharedString::from(text.to_string());
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
        self.scripting.is_by_hand = true;
        self.take_draft(script, cx);
        cx.notify();
        true
    }

    fn say_settings(&mut self, said: impl Iterator<Item = (String, Option<Given>)>) {
        if let Some(settings) = self.shown.as_ref().map(|shown| shown.settings.clone()) {
            self.trials.choose_all(&settings.chosen, said);
        }
    }
}
