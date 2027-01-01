//! The command of what is seen: the `ka render` line that draws the picture of the model, for an agent that
//! is asked to look where the person looks. It is copied from the menu at the end of the bar.

use std::path::Path;
use std::rc::Rc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{App, ClipboardItem, Context, Window};
use kassets_core::solids::Detail;
use kassets_render::{Camera, Light, View};

use super::{ModelView, moment, pixels};
use crate::named::{ENDING, typed, typed_path};
use crate::render::{CameraValues, INSIDE};
use crate::window::bar::{Offered, words};

/// Its line in the menu is `bar-more-` and this.
const COPY: &str = "copy-command";

impl ModelView {
    /// The line that draws what is seen, as it is pasted in a terminal in the opened folder, and what is seen
    /// that it does not draw. Only what differs from what the command does by itself is said. None without a
    /// model or a picture.
    pub fn picture_command(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<(String, Vec<&'static str>)> {
        let shown = self.shown.as_ref()?;
        let now = moment(cx).now;
        let (width, height) = pixels(self.hand.picture, window);
        if width == 0 || height == 0 {
            return None;
        }
        let file = Path::new(&*shown.file);
        let mut asked = vec!["ka".to_owned(), "render".to_owned(), typed_path(file)];
        let mut option = |name: &str, value: Option<String>| {
            asked.push(name.to_owned());
            asked.extend(value.map(|value| typed(&value)));
        };
        // Its textures, its project and its trial are found from there, as in the window.
        let is_below = file.parent().is_some_and(|it| !it.as_os_str().is_empty());
        if is_below {
            option("--folder", Some(".".to_owned()));
        }
        option("--size", Some(format!("{width}x{height}")));
        // Nothing is left in the project, and the line draws again each time that it is pasted.
        let picture = file.with_extension("png");
        let picture = std::env::temp_dir().join(picture.file_name().unwrap_or_default());
        option("--output", Some(picture.to_string_lossy().into_owned()));
        option("--force", None);
        // The camera of the user: the picture slides beside what covers it, and the camera stays.
        let camera = self.pose.camera(now);
        let named = self.pose.named().filter(|view| {
            let framed = Camera::named(*view, self.pose.bounds(), self.pose.aspect());
            !self.pose.is_at_eye_level() && framed == camera
        });
        match named {
            Some(View::ThreeQuarters) => {}
            Some(view) => option("--view", Some(words(view).0.to_owned())),
            None => {
                let values = serde_json::to_string(&CameraValues::from(camera));
                option("--camera", Some(values.expect("numbers are written")));
            }
        }
        let light = self.pose.light(now);
        if self.pose.is_inside() {
            option("--light", Some(INSIDE.to_owned()));
        } else if light != Light::default() {
            option("--light", Some(format!("{},{}", light.yaw, light.pitch)));
        }
        if let Some(filter) = self.pixels.tried() {
            option("--textures", Some(filter.name().to_owned()));
        }
        if let Some(worn) = self.trials.worn() {
            if let Some(variant) = &worn.variant {
                option("--variant", Some(format!("{variant}{ENDING}")));
            }
            if self.trials.is_unkept(&worn) {
                option("--trial", None);
            }
        }
        if shown.settings.with.detail == Detail::Light {
            option("--detail", Some("light".to_owned()));
        }
        let is_apart = self.breaking.is_seen(now);
        if let Some((motion, seconds)) = self.resting_moment().filter(|_| !is_apart) {
            option("--motion", Some(motion.to_owned()));
            option("--at", Some(seconds.to_string()));
        }
        let texts = &shown.settings.with.typed;
        let places = self.places_file();
        let places = places.filter(|file| texts.get(file).is_some());
        let others = match &places {
            Some(file) => texts.without(file),
            None => texts.clone(),
        };
        let left_out = [
            (places.is_some(), "places given by hand that are not saved"),
            (!others.is_empty(), "a text of a script that is not saved"),
            (self.has_new_piece(), "the piece that follows the pointer"),
            (self.is_setting_moved(), "a setting that is played"),
            (self.is_motion_played(), "a movement that plays"),
            (is_apart, "its pieces"),
            (self.lonely.is_on(), "what is seen alone"),
            (self.pose.has_sizes(), "the sizes"),
            (self.guesting.is_on(), "the model it is compared with"),
            (self.laying().is_some(), "the picture of reference"),
        ];
        let left_out = left_out.into_iter().filter(|(is_there, _)| *is_there);
        Some((asked.join(" "), left_out.map(|(_, what)| what).collect()))
    }

    /// Copies it, and says what it does not draw.
    fn copy_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((line, left_out)) = self.picture_command(window, cx) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(line));
        let detail = match left_out.as_slice() {
            [] => "Run it in the opened folder.".to_owned(),
            [one] => format!("Run it in the opened folder. It does not draw {one}."),
            [some @ .., last] => format!(
                "Run it in the opened folder. It does not draw {} or {last}.",
                some.join(", ")
            ),
        };
        let copied = Toast::success("The command of this picture is copied").detail(detail);
        toast(copied.keyed("copied"), cx);
    }

    /// Its line in the menu at the end of the bar, while a model is there.
    pub(super) fn command_in_bar(&self, cx: &mut Context<Self>) -> Option<Offered> {
        self.shown.as_ref()?;
        let view = cx.weak_entity();
        Some(Offered {
            id: COPY,
            word: "Copy the command",
            key: "".into(),
            is_on: None,
            why_not: None,
            act: Rc::new(move |window: &mut Window, cx: &mut App| {
                // The view may be closed.
                let _ = view.update(cx, |view, cx| view.copy_command(window, cx));
            }),
        })
    }
}
