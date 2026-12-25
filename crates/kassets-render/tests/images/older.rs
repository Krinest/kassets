//! The projects of older versions give the same picture: what is read of their files is drawn beside
//! what the script that made them put there, said with the types of today. No picture of that time is
//! kept: a change of the renderer that is wanted would make all of them wrong, and nobody could draw
//! them again.

#[path = "../../../kassets-core/tests/common/older.rs"]
#[allow(dead_code)]
mod kept_from;

use kassets_core::changes::{Changes, Places};
use kassets_core::variants::Variants;
use kassets_core::{Limits, Model, project, read_model};
use kassets_render::{Picture, Prepared};

use crate::compare::Difference;
use crate::model::{largest_difference, three_quarters};
use crate::parts::with;
use crate::worn::wardrobe;
use kept_from::Older;

#[test]
fn a_project_of_each_version_gives_the_same_picture() {
    for older in Older::all() {
        println!("{}", older.version);
        let (folder, limits) = (older.folder(), Limits::default());
        let path = older.file("chair");
        let reading = read_model(&folder, &path, &limits).unwrap();
        let height = |model: &Model| model.bounds().unwrap().size().y;
        let said = height(&reading.model);
        let (reading, correction) = reading.corrected(project::size_of(&folder, &path));
        assert_eq!(correction.unwrap().place, older.said("chair"));
        let times = height(&reading.model) / said;
        assert!((times - older.number("factor")).abs() < 1e-3, "{times}");

        let prepared = Prepared::new(&folder, &reading.model, &limits);
        let request = three_quarters(prepared.bounds, 192, 192);
        let places = Places::of(&reading.model);
        let draw = |changes: &Changes| -> Picture {
            let looks = places.looks(changes);
            assert_eq!(looks.waiting(), []);
            with(&prepared, |renderer, scene| {
                let dressed = wardrobe(renderer, Limits::default());
                let dressed = dressed.dress_whole(scene, &folder, &looks);
                assert_eq!(dressed.wrong, []);
                renderer.picture(scene, &request).unwrap()
            })
        };
        let variants = Variants::of(&folder).unwrap();
        let kept = variants.open(older.said("blue_file")).unwrap();
        let drawn = draw(&kept.changes);
        let expected = draw(&older.blue("blue_roughness"));
        assert_eq!(largest_difference(&expected, &drawn), 0);
        // And it is not the picture of the model alone.
        let alone = Difference::between(&draw(&Changes::default()), &drawn).unwrap();
        assert!(alone.changed > 1000, "{alone}");
    }
}
