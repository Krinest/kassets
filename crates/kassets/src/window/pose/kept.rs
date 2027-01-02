//! A pose as it is kept until the next start, and back.

use gpui_design_system::motion::Motion;
use gpui_kit::SharedString;
use kassets_core::glam::Vec3;
use kassets_core::state::{Aim, Eyes, Look};
use kassets_render::{EyeLevel, FIELD_OF_VIEW, Light, View};

use super::{DISTANCE, FIELD, HEIGHT, Pose, Scale};
use crate::window::bar;

impl Pose {
    /// What is kept of it for the model of this file. The camera may still be the one of another
    /// model, when this one was not shown yet: only the side it is seen from is then of use.
    pub fn look(&self, file: &SharedString) -> Look {
        let name = |view: Option<View>| view.map(|view| bar::words(view).0.to_owned());
        // What is seen alone is only looked at.
        let (free, is_at_eye_level) = self.kept_free();
        let camera = &free.camera;
        let is_by_hand = free.named.is_none();
        let by_hand = |value| is_by_hand.then_some(value);
        let aim = Aim {
            target: camera.target.to_array(),
            distance: camera.distance,
            back: self
                .has_sizes
                .then_some((free.back.0, free.back.1.to_array())),
            corrected: self.factor,
        };
        let is_usual = camera.field_of_view == FIELD_OF_VIEW;
        let usual = EyeLevel::default();
        let changed = |value: f32, usual: f32| (value != usual).then_some(value);
        let values = &self.eyes.values;
        Look {
            view: name(free.named),
            yaw: by_hand(camera.yaw),
            pitch: by_hand(camera.pitch),
            // The field of view is not kept: from the same place, a camera with another one sees something
            // else.
            aim: (is_by_hand && is_usual && self.file == *file).then_some(aim),
            light: Some(self.light.target()),
            // What was turned on to go under a roof is not a choice.
            is_inside: self.is_inside() && !self.is_inside_lent(),
            has_sizes: self.has_sizes,
            is_at_eye_level,
            eyes: Eyes {
                view: name(self.eyes.named).filter(|_| is_at_eye_level),
                yaw: is_at_eye_level.then_some(self.eyes.yaw),
                height: changed(values.height, usual.height),
                distance: changed(values.distance, usual.distance),
                field_of_view: changed(values.field_of_view, usual.field_of_view),
            },
        }
    }

    /// Where the model of this file was looked at from. It is still, and stays so once the model
    /// gives its shape by [`Self::reshape`].
    pub fn of(look: &Look, file: SharedString) -> Self {
        let mut pose = Self {
            file,
            ..Self::default()
        };
        pose.light = Motion::settled(look.light.unwrap_or(Light::default().yaw));
        pose.inside = Motion::settled(f32::from(u8::from(look.is_inside)));
        pose.has_sizes = look.has_sizes;
        pose.sizes = Motion::settled(f32::from(u8::from(look.has_sizes)));

        let free = &mut pose.free;
        if let Some(view) = named(look.view.as_deref()) {
            free.named = Some(view);
        } else if look.yaw.is_some() || look.pitch.is_some() {
            free.named = None;
            free.camera.yaw = look.yaw.unwrap_or(free.camera.yaw);
            free.camera.pitch = look.pitch.unwrap_or(free.camera.pitch);
        }
        match look.aim.filter(|_| free.named.is_none()) {
            Some(aim) => {
                free.camera.target = aim.target.into();
                free.camera.distance = aim.distance;
                pose.factor = aim.corrected;
                let back = aim.back.map(|(by, moved)| (by, Vec3::from(moved)));
                free.back = back.unwrap_or(free.back);
            }
            None => {
                pose.frame();
                if pose.free.named.is_none() {
                    // Not one of its cameras: the model is framed when it comes.
                    pose.file = SharedString::default();
                }
            }
        }

        let eyes = &look.eyes;
        let usual = EyeLevel::default();
        let within = |value: Option<f32>, scale: &Scale, usual| {
            let is_in = |value: &f32| (scale.min as f32..=scale.max as f32).contains(value);
            value.filter(is_in).unwrap_or(usual)
        };
        pose.eyes.values = EyeLevel {
            height: within(eyes.height, &HEIGHT, usual.height),
            distance: within(eyes.distance, &DISTANCE, usual.distance),
            field_of_view: within(eyes.field_of_view, &FIELD, usual.field_of_view),
        };
        pose.is_at_eye_level = look.is_at_eye_level;
        // Nobody looks from right above.
        let view = named(eyes.view.as_deref()).filter(|view| *view != View::Top);
        if view.is_some() || eyes.yaw.is_some() {
            pose.eyes.named = view;
        }
        pose.eyes.yaw = eyes.yaw.unwrap_or(pose.eyes.yaw);
        pose.goal = pose.wanted();
        pose.from = pose.goal;
        pose.frame_when_covered();
        pose
    }
}

fn named(name: Option<&str>) -> Option<View> {
    let name = name?;
    let mut views = View::ALL.into_iter();
    views.find(|view| bar::words(*view).0 == name)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use kassets_core::model::Bounds;

    use super::*;
    use crate::window::pose::{Act, Moment};

    const FILE: &str = "seats/chair.glb";

    fn chair() -> Bounds {
        Bounds {
            min: Vec3::ZERO,
            max: Vec3::new(0.5, 0.9, 0.5),
        }
    }

    fn at() -> Moment {
        Moment {
            now: Instant::now(),
            is_calm: false,
        }
    }

    fn after(acts: &[Act]) -> Pose {
        let mut pose = Pose::default();
        pose.show(chair());
        pose.file = FILE.into();
        pose.shape(1.6);
        for act in acts {
            pose.act(*act, Duration::ZERO, at());
        }
        pose
    }

    /// The same model, shown at the next start.
    fn next(look: &Look) -> Pose {
        let mut pose = Pose::of(look, FILE.into());
        pose.shape(1.6);
        match *pose.file == *FILE {
            true => pose.reshape(chair()),
            false => pose.show(chair()),
        }
        pose
    }

    #[test]
    fn a_pose_comes_back_to_the_last_bit() {
        let toward = [0.2, 0.1];
        let by_hand = [
            Act::Turn(-130.0, 9.3),
            Act::Move(0.13, 0.07),
            Act::Closer { steps: 2.3, toward },
            Act::Light(77.7),
        ];
        let eyes = Act::Eyes(EyeLevel {
            height: 1.23,
            distance: 4.56,
            field_of_view: 47.0,
        });
        let cases: [&[Act]; 9] = [
            &[],
            &[Act::Look(View::Left), Act::Light(-30.0)],
            &[Act::Light(-30.0), Act::Inside],
            &by_hand,
            &[by_hand[0], by_hand[1], Act::Sizes],
            &[Act::Sizes, by_hand[0], by_hand[1]],
            &[by_hand[0], Act::EyeLevel, eyes, Act::Turn(33.3, 2.0)],
            &[Act::Look(View::Back), Act::EyeLevel, Act::Sizes],
            &[eyes],
        ];
        for acts in cases {
            let before = after(acts);
            let now = at().now;
            let mut back = next(&before.look(&FILE.into()));
            assert!(!back.is_moving(now), "{acts:?}");
            assert_eq!(back.camera(now), before.camera(now), "{acts:?}");
            assert_eq!(back.light(now), before.light(now), "{acts:?}");
            assert_eq!(back.inside(now), before.inside(now), "{acts:?}");
            assert_eq!(back.beside(now), before.beside(now), "{acts:?}");
            assert_eq!(back.named(), before.named(), "{acts:?}");
            assert_eq!(back.eyes(), before.eyes(), "{acts:?}");
            // It is kept the same again.
            let file = FILE.into();
            assert_eq!(back.look(&file), before.look(&file), "{acts:?}");

            // What is under the eye level and the sizes comes back too.
            let mut before = before;
            for act in [Act::EyeLevel, Act::Sizes] {
                before.act(act, Duration::ZERO, at());
                back.act(act, Duration::ZERO, at());
                let now = at().now;
                assert_eq!(back.camera(now), before.camera(now), "{acts:?} {act:?}");
            }
        }
    }

    #[test]
    fn a_camera_of_another_model_only_gives_its_side() {
        let before = after(&[Act::Turn(100.0, 5.0), Act::Move(0.3, 0.3)]);
        let look = before.look(&"seats/stool.glb".into());
        assert_eq!(look.aim, None);
        let mut expected = after(&[Act::Turn(100.0, 5.0)]);
        expected.show(chair());
        let now = at().now;
        assert_eq!(next(&look).camera(now), expected.camera(now));
        assert_eq!(next(&look).named(), None);
    }

    #[test]
    fn what_is_wrong_is_as_when_a_model_is_first_seen() {
        let look = Look {
            view: Some("from below".into()),
            eyes: Eyes {
                view: Some("top".into()),
                height: Some(0.01),
                distance: Some(4.0),
                field_of_view: Some(179.0),
                ..Eyes::default()
            },
            ..Look::default()
        };
        let (back, usual, now) = (next(&look), after(&[]), at().now);
        assert_eq!(back.camera(now), usual.camera(now));
        assert_eq!(back.named(), usual.named());
        let (eyes, usual) = (back.eyes(), usual.eyes());
        assert_eq!((eyes.height, eyes.distance), (usual.height, 4.0));
        assert_eq!(eyes.field_of_view, usual.field_of_view);
    }
}
