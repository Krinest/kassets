//! The look of a part is copied, put on others, kept under a name and used again. All is done by the
//! keys and by the pointer, and read again on the disk.

use gpui_kit::{ClipboardItem, ElementId};
use kassets_core::Role;
use kassets_core::changes::{Appearance, Changes, Look, Said, Share, Target};
use kassets_core::looks::{KeptLook, KeptLooks};
use kassets_core::watch;

use super::column::model;
use super::keeping::the_only;
use super::kept::{BACK, SEAT, dressed};
use super::*;
use crate::window::choice::How;
use crate::window::tests::difference;

/// Two models whose pictures are inside them, and a window on the first one.
fn two_chairs(cx: &mut TestAppContext) -> (Bench, [PathBuf; 2]) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("opened");
    fs::create_dir_all(&folder).unwrap();
    let files = ["chair.glb", "chair_simple.glb"].map(|name| folder.join(name));
    for file in &files {
        fs::copy(demo().join(file.file_name().unwrap()), file).unwrap();
    }
    (Bench::starts(home, &folder, cx), files)
}

/// The looks of the project, by name.
fn looks(model: &Path) -> Vec<KeptLook> {
    let folder = Folder::open(model.parent().unwrap()).unwrap();
    KeptLooks::of(&folder).unwrap().list().unwrap().looks
}

fn the_look(model: &Path) -> KeptLook {
    let mut all = looks(model);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn tile(look: &KeptLook) -> String {
    format!("look-of-{}", look.file)
}

fn metal(look: &Look) -> Option<f32> {
    look.metallic.map(Share::get)
}

impl Bench {
    /// The row of a part in the list, by its path.
    fn part(&self, part: &str) -> usize {
        let target = Target::Object(part.to_owned());
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).parts.tree().places()[&target]
        })
    }

    fn chooses(&mut self, part: usize) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, cx| {
                view.parts.choose(part, How::Alone);
                cx.notify();
            });
        });
        self.settle();
    }

    /// What each piece of a part looks like.
    fn seen_on(&self, part: usize) -> Vec<Look> {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let looks = view.trials.looks().expect("a model");
            let pieces = view.parts.tree().pieces(part);
            pieces.map(|piece| looks.of(piece)).collect()
        })
    }

    fn clipboard(&self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|item| item.text())
    }

    /// Chooses another model in the library.
    fn turns_to(&mut self, file: &Path) {
        self.click(&model(&fs::canonicalize(file).unwrap()));
        let name = file.file_stem().unwrap().to_str();
        self.wait("the other chair", |bench| bench.shown().as_deref() == name);
        self.settle();
    }

    fn hovers(&mut self, id: &str) {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, cx| window.hover(id, cx));
        self.settle();
        dressed(self);
    }

    /// Keeps the look of what is chosen, on the page that is open.
    fn keeps_the_look(&mut self, name: &str) {
        self.click("look-keep");
        assert!(self.sees("look-name-field"), "no name is asked");
        self.write(name);
        self.press("enter");
        assert!(!self.sees("look-name-field"), "a name is still asked");
    }

    fn is_told(&self, start: &str) -> bool {
        self.toasts().iter().any(|said| said.starts_with(start))
    }
}

#[gpui_kit::test]
fn the_look_of_a_part_is_put_on_another(cx: &mut TestAppContext) {
    let (mut bench, files) = two_chairs(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    let before = bench.tried();
    let (seat, back) = (bench.part(SEAT), bench.part(BACK));

    // By the keys, on the same model and in one step.
    bench.chooses(seat);
    bench.press("ctrl-c");
    assert!(bench.is_told("Look of seat copied"), "{:?}", bench.toasts());
    let copied = bench.clipboard().expect("it is copied");
    assert_eq!(bench.tried(), before);
    bench.chooses(back);
    bench.press("ctrl-v");
    dressed(&mut bench);
    let seen = bench.seen_on(back);
    assert!(seen.iter().all(|look| *look == seen[0]));
    assert_eq!(metal(&seen[0]), Some(0.5));
    assert!(seen[0].texture.is_some());
    let after = bench.tried();
    bench.press("ctrl-z");
    assert_eq!(bench.tried(), before);
    bench.press("ctrl-shift-z");
    assert_eq!(bench.tried(), after);

    // On another one, by the menu of its part, and it is kept as any change is.
    bench.turns_to(&files[1]);
    let row = ElementId::from(("part", 1_usize));
    let at = bench
        .cx
        .update(|window, _| window.find(row).bounds().center());
    let (button, none) = (MouseButton::Right, Modifiers::none());
    bench.cx.simulate_mouse_down(at, button, none);
    bench.cx.simulate_mouse_up(at, button, none);
    bench.settle();
    assert!(bench.sees("part-look-copy"));
    bench.click("part-look-put");
    dressed(&mut bench);
    assert_eq!(bench.seen_on(1), [seen[0].clone()]);
    bench.keeps("part-keep", "Dressed");
    // Its pictures are now those of the project.
    let tried = bench.tried();
    assert_eq!(the_only(&files[1]).changes, tried);

    // Anything else in the clipboard is not for this, and a field has these keys for itself.
    let said = bench.toasts();
    for text in ["hello", &copied[1..], ""] {
        let item = ClipboardItem::new_string(text.to_owned());
        bench.cx.write_to_clipboard(item);
        bench.press("ctrl-v");
        assert_eq!(bench.tried(), tried);
    }
    assert_eq!(bench.toasts(), said);
    bench.press("ctrl-f");
    bench.write("chair");
    bench.press("ctrl-a");
    bench.press("ctrl-c");
    assert_eq!(bench.clipboard().as_deref(), Some("chair"));
}

#[gpui_kit::test]
fn a_look_is_kept_and_used_again(cx: &mut TestAppContext) {
    let (mut bench, [file, _]) = two_chairs(cx);
    let project = content(file.parent().unwrap());
    bench.press("p");
    bench.tries(SEAT, 0.5);
    let (seat, back) = (bench.part(SEAT), bench.part(BACK));
    bench.chooses(seat);
    bench.press("t");
    // There is none yet: the page is no longer for it.
    let tiles = bench.library.read_with(&bench.cx, |library, cx| {
        library.view.read(cx).texture_tiles_there()
    });
    assert_eq!(tiles[..2], ["look-keep", "texture-as-opened"]);
    // Giving up the name writes nothing.
    bench.click("look-keep");
    bench.write("Si");
    bench.press("escape");
    assert!(!bench.sees("look-name-field") && bench.sees("texture-page"));
    assert_eq!(content(file.parent().unwrap()), project);
    bench.keeps_the_look("Silk");
    let silk = the_look(&file);
    assert_eq!(silk.name, "Silk");
    assert!(bench.is_told("Silk kept"), "{:?}", bench.toasts());

    // It is the first tile, for another part, worn as long as it is pointed at.
    bench.chooses(back);
    let tiles = bench.library.read_with(&bench.cx, |library, cx| {
        library.view.read(cx).texture_tiles_there()
    });
    assert_eq!(tiles[..2], [tile(&silk), "look-keep".to_owned()]);
    let before = bench.tried();
    bench.hovers(&tile(&silk));
    assert_eq!(metal(&bench.seen_on(back)[0]), Some(0.5));
    bench.hovers("textures-back");
    assert_eq!(bench.tried(), before);
    bench.click(&tile(&silk));
    dressed(&mut bench);
    assert_eq!(metal(&bench.seen_on(back)[0]), Some(0.5));
    bench.press("escape");
    assert!(!bench.sees("texture-page"));
    bench.press("ctrl-z");
    assert_eq!(bench.tried(), before);

    // It has another name, then is deleted, and both are taken back.
    bench.press("t");
    bench.right_click(&tile(&silk));
    bench.click("look-rename");
    bench.write("Satin");
    bench.press("enter");
    assert_eq!(the_look(&file).name, "Satin");
    assert!(bench.is_told("Silk is now Satin"), "{:?}", bench.toasts());
    bench.undoes();
    assert!(the_look(&file).is_as(&silk));
    bench.right_click(&tile(&silk));
    bench.click("look-delete");
    assert!(looks(&file).is_empty() && !bench.sees(&tile(&silk)));
    assert!(bench.is_told("Silk deleted"), "{:?}", bench.toasts());
    bench.undoes();
    assert!(the_look(&file).is_as(&silk) && bench.sees(&tile(&silk)));

    // What something else writes there is on the page too.
    let kept = file.with_file_name("kassets").join("looks/red.toml");
    fs::write(&kept, "name = \"Red\"\ntint = \"#ff0000\"\n").unwrap();
    bench.changed(&watch::Changes {
        looks: true,
        ..watch::Changes::default()
    });
    bench.settle();
    assert!(bench.sees("look-of-red"));
    // Another window finds them.
    let home = bench.close();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    bench.chooses(back);
    bench.press("t");
    assert!(bench.sees("look-of-red") && bench.sees(&tile(&silk)));
}

#[gpui_kit::test]
fn a_changed_look_changes_no_part(cx: &mut TestAppContext) {
    let (mut bench, [file, _]) = two_chairs(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    let (seat, back) = (bench.part(SEAT), bench.part(BACK));
    bench.chooses(seat);
    bench.press("t");
    bench.keeps_the_look("Silk");
    let silk = the_look(&file);
    bench.chooses(back);
    bench.click(&tile(&silk));
    let worn = bench.seen_on(back);
    assert_eq!(metal(&worn[0]), Some(0.5));

    // The same name takes the place of the one that is there.
    bench.press("escape");
    bench.tries(SEAT, 0.75);
    bench.chooses(seat);
    bench.press("t");
    bench.keeps_the_look("silk");
    let changed = the_look(&file);
    assert_eq!((&changed.file, changed.name.as_str()), (&silk.file, "Silk"));
    let metallic = |look: &Appearance| look.settings().metallic.and_then(Said::value);
    let metallic = metallic(&changed.look).map(Share::get);
    assert_eq!(metallic, Some(0.75));
    assert_eq!(bench.seen_on(back), worn);
    // Nor does its end.
    bench.right_click(&tile(&silk));
    bench.click("look-delete");
    assert!(looks(&file).is_empty());
    assert_eq!(bench.seen_on(back), worn);
}

#[gpui_kit::test]
fn the_texture_inside_a_model_goes_with_its_look(cx: &mut TestAppContext) {
    let (mut bench, [file, other]) = two_chairs(cx);
    let folder = file.parent().unwrap().to_owned();
    let project = content(&folder);
    bench.press("p");
    let seat = bench.part(SEAT);
    bench.chooses(seat);
    // Copied and put on another model, it is only tried: nothing of the project has changed.
    bench.press("ctrl-c");
    bench.turns_to(&other);
    let before = bench.screen.picture();
    bench.chooses(1);
    bench.press("ctrl-v");
    dressed(&mut bench);
    let tried = bench.seen_on(1)[0].texture.clone();
    let tried = tried.expect("it has the pictures of the seat");
    assert!(tried.files().values().all(|file| file.is_elsewhere()));
    assert!(difference(&before, &bench.screen.picture()) > 0.01);
    assert_eq!(content(&folder), project);
    // They are in the project once the variant is kept.
    bench.keeps("part-keep", "Dressed");
    let kept = the_only(&other).file;
    let kept = folder.join(format!("kassets/variants/{kept}.toml"));
    let kept = fs::read_to_string(kept).unwrap();
    assert!(kept.contains("kassets/textures/") && !kept.contains("pictures/"));
    drop(bench.close());

    // So they are once the look is kept. Taken back, nothing is left of it in the project.
    let (mut bench, [file, other]) = two_chairs(cx);
    let folder = file.parent().unwrap().to_owned();
    // Not when: a folder that had another one in it was written.
    let held = || {
        content(&folder)
            .into_iter()
            .map(|(path, (bytes, _))| (path, bytes))
    };
    let project: Vec<_> = held().collect();
    bench.press("p");
    bench.chooses(seat);
    bench.press("t");
    bench.keeps_the_look("Fabric");
    assert!(held().ne(project.clone()));
    bench.undoes();
    assert!(held().eq(project));
    bench.keeps_the_look("Fabric");
    let look = the_look(&file);
    let worn = look.look.settings().texture.clone().and_then(Said::value);
    let worn = worn.expect("it has the pictures of the seat");
    let roles = [Role::Colour, Role::Normal, Role::Roughness];
    for role in roles {
        let path = worn.files()[&role].path();
        assert!(path.starts_with("kassets/textures/"), "{path}");
        assert!(folder.join(path).is_file(), "{path}");
    }

    // The other model wears them.
    bench.press("escape");
    bench.turns_to(&other);
    let before = bench.screen.picture();
    bench.chooses(1);
    bench.press("t");
    bench.click(&tile(&look));
    dressed(&mut bench);
    assert_eq!(bench.seen_on(1)[0].texture.as_ref(), Some(&worn));
    assert!(difference(&before, &bench.screen.picture()) > 0.01);
}

#[gpui_kit::test]
fn a_look_that_is_put_is_asked_about_when_its_tab_is_closed(cx: &mut TestAppContext) {
    let (mut bench, [file, _]) = two_chairs(cx);
    let project = content(file.parent().unwrap());
    bench.press("p");
    let (seat, back) = (bench.part(SEAT), bench.part(BACK));
    bench.chooses(seat);
    bench.press("ctrl-c");
    bench.chooses(back);
    bench.press("ctrl-v");
    dressed(&mut bench);
    let tried = bench.tried();
    assert_ne!(tried, Changes::default());
    bench.enters();
    bench.press("ctrl-w");
    assert!(bench.sees("leave-action"), "nothing is asked");
    // Left, it is there the next time, and still only tried.
    bench.click("leave-stay");
    assert_eq!(bench.tried(), tried);
    assert_eq!(content(file.parent().unwrap()), project);
}
