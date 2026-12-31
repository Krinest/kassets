//! The look of a part: copied, kept in a file of the project, and put on other parts.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use image::codecs::png::PngEncoder;
use image::{DynamicImage, ExtendedColorType, ImageEncoder};
use kassets_core::changes::text::TextError;
use kassets_core::changes::{
    Appearance, Changes, Layer, LayerId, Layers, Look, Mask, Piece, Places, Said, Settings, Share,
    Target, TextureFile, Tint, Trial, Worn,
};
use kassets_core::export::as_seen;
use kassets_core::glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::looks::{KeptError, KeptLook, KeptLooks, LOOKS, LookError, Pictures, Taken};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Wrap,
};
use kassets_core::variants::{TEXTURES, Variants};
use kassets_core::{Folder, Limits, Model, Role};

// ---------------------------------------------------------------- what is made by hand

/// 16 x 16 pixels.
fn picture(pixel: impl Fn(u8, u8) -> [u8; 3]) -> Vec<u8> {
    let pixels: Vec<u8> = (0..=255).flat_map(|at| pixel(at % 16, at / 16)).collect();
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&pixels, 16, 16, ExtendedColorType::Rgb8)
        .unwrap();
    bytes
}

fn green(x: u8, y: u8) -> [u8; 3] {
    [20 + x, 90 + y * 9, 40 + x * 2]
}

fn packed(x: u8, y: u8) -> [u8; 3] {
    [200, 80 + x * 4, y * 16]
}

fn map(texture: usize, channel: Channel) -> Option<Map> {
    Some(Map {
        texture,
        channel,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    })
}

fn square(material: usize) -> Surface {
    let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    Surface {
        material: Some(material),
        positions: corners.map(|corner| corner.extend(0.0)).to_vec(),
        normals: vec![Vec3::Z; 4],
        tangents: Vec::new(),
        uv_sets: vec![corners.to_vec()],
        colours: Vec::new(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    }
}

/// A model of one object, which has a part for each material.
fn model(object: &str, materials: Vec<Material>, pictures: Vec<Vec<u8>>) -> Model {
    let texture = |bytes: Vec<u8>| Texture {
        name: "picture".to_owned(),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    };
    Model {
        meshes: vec![Mesh {
            name: object.to_owned(),
            surfaces: (0..materials.len()).map(square).collect(),
        }],
        materials,
        textures: pictures.into_iter().map(texture).collect(),
        parts: vec![Part {
            name: object.to_owned(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        ..Model::default()
    }
}

fn plain(name: &str, color: Vec3, roughness: f32) -> Material {
    Material {
        name: name.to_owned(),
        rank: 1,
        base_color: color,
        roughness,
        metallic: 0.0,
        ..Material::default()
    }
}

/// Its `Wood` has a picture for its colour, and one for its roughness and its metal.
fn chair() -> Model {
    let wood = Material {
        base_color_map: map(0, Channel::Rgb),
        roughness_map: map(1, Channel::Green),
        metallic: 1.0,
        metallic_map: map(1, Channel::Blue),
        ..plain("Wood", Vec3::ONE, 0.5)
    };
    let materials = vec![wood, plain("Legs", Vec3::splat(0.2), 0.7)];
    model("Chair", materials, vec![picture(green), picture(packed)])
}

fn lamp() -> Model {
    let materials = vec![plain("Shade", Vec3::ONE, 0.9), plain("Foot", Vec3::X, 0.3)];
    model("Lamp", materials, Vec::new())
}

/// In the state folder of the user.
const PICTURES: &str = "state/kassets/pictures";

const WOOD: usize = 0;
const LEGS: usize = 1;
const SHADE: usize = 0;
const FOOT: usize = 1;

fn piece(material: usize) -> Piece {
    Piece {
        part: 0,
        material: Some(material),
    }
}

fn target(name: &str) -> Target {
    Target::Material(name.to_owned())
}

fn share(value: f32) -> Option<Said<Share>> {
    Share::new(value).map(Said::To)
}

fn worn(folder: &Folder, file: &Path) -> Option<Said<Worn>> {
    let file = TextureFile::chosen(folder, file).unwrap();
    Worn::new(BTreeMap::from([(Role::Colour, file)])).map(Said::To)
}

fn layer(tint: [u8; 3]) -> Layer {
    Layer {
        id: LayerId::new(7).unwrap(),
        name: "Dust".into(),
        strength: Share::new(0.4).unwrap(),
        mask: Mask::Everywhere,
        settings: Settings {
            tint: Some(Said::To(Tint(tint))),
            ..Settings::default()
        },
    }
}

/// A tint, a roughness, a texture of the project and a layer.
fn silk(home: &Home) -> Appearance {
    let settings = Settings {
        texture: worn(&home.folder(), &home.path("project/silk_color.png")),
        tint: Some(Said::To(Tint([10, 20, 30]))),
        roughness: share(0.25),
        ..Settings::default()
    };
    Appearance::new(settings, [layer([200, 200, 200])])
}

/// A project, and a folder beside it.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        for (file, bytes) in [
            ("project/kassets.toml", Vec::new()),
            ("project/seats/chair.glb", b"content".to_vec()),
            ("project/silk_color.png", picture(|x, y| [x, y, 9])),
            ("away/wool_color.png", picture(|x, y| [y, x, 90])),
        ] {
            let path = home.path(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        home
    }

    /// The real path, as the core gives it.
    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(path)
    }

    fn open(&self, path: &str) -> Folder {
        Folder::open(&self.path(path)).unwrap()
    }

    fn folder(&self) -> Folder {
        self.open("project")
    }

    fn looks(&self) -> KeptLooks {
        KeptLooks::of(&self.folder()).unwrap()
    }

    fn take(&self, model: &Model, changes: &Changes, material: usize) -> Taken {
        let looks = Places::of(model).looks(changes);
        let taken = self
            .looks()
            .take(model, &looks, piece(material), Some(&self.pictures()));
        taken.unwrap()
    }

    fn pictures(&self) -> Pictures {
        Pictures::beside(&self.path("state/kassets/state.toml"))
    }

    /// Every file and folder of the project, with what a file holds.
    fn project(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut all = BTreeMap::new();
        let mut folders = vec![self.path("project")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let bytes = if path.is_dir() {
                    folders.push(path.clone());
                    Vec::new()
                } else {
                    fs::read(&path).unwrap()
                };
                all.insert(path, bytes);
            }
        }
        all
    }

    fn file(&self, kept: &KeptLook) -> PathBuf {
        self.path("project").join(kept.path())
    }

    fn text(&self, kept: &KeptLook) -> String {
        fs::read_to_string(self.file(kept)).unwrap()
    }

    /// Writes a look by hand.
    fn by_hand(&self, file: &str, text: &str) -> PathBuf {
        let path = self.path("project").join(LOOKS).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// The names in a folder of the project, sorted.
    fn names(&self, folder: &str) -> Vec<String> {
        self.names_in(&format!("project/{folder}"))
    }

    fn names_in(&self, folder: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.path(folder)) else {
            return Vec::new();
        };
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }
}

fn names(looks: &KeptLooks) -> Vec<String> {
    let listed = looks.list().unwrap();
    assert!(listed.unread.is_empty() && !listed.cut);
    listed.looks.into_iter().map(|look| look.name).collect()
}

/// What a piece has under some changes: its settings, and the layers without their numbers.
fn seen(model: &Model, changes: &Changes, material: usize) -> (Look, Vec<Layer>) {
    let looks = Places::of(model).looks(changes);
    let look = Look {
        layers: [].into(),
        ..looks.of(piece(material))
    };
    let layers = looks.layers(piece(material)).iter().cloned();
    let id = LayerId::new(1).unwrap();
    (look, layers.map(|layer| Layer { id, ..layer }).collect())
}

fn pixels(bytes: &[u8]) -> DynamicImage {
    image::load_from_memory(bytes).unwrap()
}

// ---------------------------------------------------------------- the scenarios

#[test]
fn the_look_of_a_part_is_put_on_another() {
    let home = Home::new();
    let chair = chair();
    let mut changes = Changes::default();
    changes.put(target("Legs"), silk(&home).settings().clone());
    let layers = Layers {
        list: vec![layer([200, 200, 200])],
        ..Layers::default()
    };
    changes.put_layers(target("Legs"), layers);
    let taken = home.take(&chair, &changes, LEGS);
    assert!(taken.lost.is_empty() && home.names_in("state").is_empty());
    // The metal is the one of the model: it is a part of what is seen.
    let expected = Settings {
        metallic: share(0.0),
        ..silk(&home).settings().clone()
    };
    assert_eq!(taken.look.settings(), &expected);

    // On the same model.
    let places = Places::of(&chair);
    let mut trial = Trial::new(changes.clone());
    trial.dress(&places, &[target("Wood")], &taken.look);
    let (wood, on_wood) = seen(&chair, trial.changes(), WOOD);
    let (legs, on_legs) = seen(&chair, trial.changes(), LEGS);
    assert_eq!(wood.tint, legs.tint);
    assert_eq!(wood.texture, legs.texture);
    assert_eq!(wood.roughness, Share::new(0.25));
    assert_eq!(wood.metallic, Share::new(0.0));
    assert_eq!((on_wood.len(), &on_wood), (1, &on_legs));
    // The part it comes from is as it was, and all of it is one gesture.
    assert_eq!(
        seen(&chair, trial.changes(), LEGS),
        seen(&chair, &changes, LEGS)
    );
    let dressed = trial.changes().clone();
    trial.dress(&places, &[target("Wood")], &taken.look);
    assert_eq!(trial.changes(), &dressed);
    assert!(trial.undo());
    assert_eq!(trial.changes(), &changes);

    // On another one, where it takes the place of all that is there but for what is hidden.
    let lamp = lamp();
    let places = Places::of(&lamp);
    let mut before = Changes::default();
    let settings = Settings {
        tint: Some(Said::To(Tint([1, 2, 3]))),
        hidden: true,
        ..Settings::default()
    };
    before.put(target("Shade"), settings);
    let layers = Layers {
        list: vec![layer([9, 9, 9]), layer([8, 8, 8])],
        ..Layers::default()
    };
    before.put_layers(target("Shade"), layers);
    let mut trial = Trial::new(before.clone());
    trial.dress(&places, &[target("Shade")], &taken.look);
    let (shade, on_shade) = seen(&lamp, trial.changes(), SHADE);
    assert!(shade.hidden);
    assert_eq!(shade.tint, legs.tint);
    assert_eq!(on_shade, on_legs);
    let foot = seen(&lamp, trial.changes(), FOOT);
    assert_eq!(foot, seen(&lamp, &Changes::default(), FOOT));
    trial.undo();
    assert_eq!(trial.changes(), &before);

    // A look that says nothing leaves the part as its model says.
    trial.dress(&places, &[target("Shade")], &Appearance::default());
    let (shade, on_shade) = seen(&lamp, trial.changes(), SHADE);
    assert!(shade.tint.is_none() && shade.hidden && on_shade.is_empty());

    // One that is not changed has the look of its model.
    let taken = home.take(&lamp, &Changes::default(), FOOT);
    let expected = Settings {
        tint: Some(Said::To(Tint([255, 0, 0]))),
        roughness: share(0.3),
        metallic: share(0.0),
        ..Settings::default()
    };
    assert_eq!(taken.look, Appearance::new(expected, []));
}

#[test]
fn a_look_is_kept_and_used_again() {
    let home = Home::new();
    let looks = home.looks();
    assert!(names(&looks).is_empty());
    // To look writes nothing.
    assert!(!home.path("project/kassets").exists());

    let kept = looks.keep(" Dark silk ", &silk(&home)).unwrap();
    assert!(kept.file.starts_with("dark-silk-"), "{}", kept.file);
    assert_eq!(kept.file.len(), "dark-silk-".len() + 4);
    assert_eq!(
        home.text(&kept),
        "version = 1\nname = \"Dark silk\"\ntexture = { color = \"silk_color.png\" }\n\
         tint = \"#0a141e\"\nroughness = 0.25\n\n[[layer]]\nid = 1\nname = \"Dust\"\n\
         strength = 0.4\nmask = \"everywhere\"\ntint = \"#c8c8c8\"\n"
    );
    let read = home.looks().open(&kept.file).unwrap();
    assert!(read.is_as(&kept) && read.wrong.is_empty());
    assert_eq!((&read.name[..], &read.look), ("Dark silk", &silk(&home)));
    let lamp = lamp();
    let mut trial = Trial::default();
    trial.dress(&Places::of(&lamp), &[target("Foot")], &read.look);
    let (foot, _) = seen(&lamp, trial.changes(), FOOT);
    assert_eq!(foot.tint, Some(Tint([10, 20, 30])));

    // From a folder of the project, the same picture by its whole path.
    let seats = KeptLooks::of(&home.open("project/seats")).unwrap();
    assert_eq!(seats.root(), home.path("project"));
    let there = seats.open(&kept.file).unwrap();
    let texture = there.look.settings().texture.clone().unwrap();
    let file = texture.value().unwrap().files()[&Role::Colour].clone();
    let real = file.locate(&home.open("project/seats")).unwrap();
    assert_eq!(real, home.path("project/silk_color.png"));

    // What is not known and what is remarked stay, whatever is changed.
    let text = "# mine\nname = 'Red' # of the shop\ntint = \"#ff0000\"\nlater = [1, 2]\n";
    home.by_hand("red.toml", text);
    let red = looks.open("red").unwrap();
    let named = looks.rename(&red, "Blood").unwrap();
    assert_eq!(home.text(&named), text.replace("'Red'", "\"Blood\""));
    assert_eq!(named.file, "red");
    let why = looks.rename(&named, "DARK SILK").unwrap_err();
    assert!(matches!(why, LookError::Taken(name) if name == "Dark silk"));
    let over = looks.keep_over(&named, &silk(&home)).unwrap();
    let text = home.text(&over);
    for part in ["# mine", "# of the shop", "later = [1, 2]", "\"#0a141e\""] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert_eq!(looks.open("red").unwrap().look, silk(&home));
    assert_eq!(names(&looks), ["Blood", "Dark silk"]);
    // Undone, it is the one of before, to the byte.
    looks.take_back_kept(&over, Some(&named), &[]).unwrap();
    assert!(looks.open("red").unwrap().is_as(&named));

    let deleted = looks.delete(&kept).unwrap();
    assert_eq!(names(&looks), ["Blood"]);
    assert!(looks.put_back(&deleted).unwrap().is_as(&kept));
    // What something else wrote is left.
    let other = home.text(&kept).replace("0.25", "0.5");
    fs::write(home.file(&kept), &other).unwrap();
    for refused in [
        looks.delete(&kept).map(|_| ()),
        looks.rename(&kept, "Silk").map(|_| ()),
        looks.keep_over(&kept, &Appearance::default()).map(|_| ()),
        looks.take_back_kept(&kept, None, &[]),
    ] {
        assert!(matches!(refused, Err(LookError::Kept(KeptError::Changed))));
    }
    assert_eq!(home.text(&kept), other);
}

#[test]
fn a_changed_look_changes_no_part() {
    let home = Home::new();
    let looks = home.looks();
    let kept = looks.keep("Silk", &silk(&home)).unwrap();
    let lamp = lamp();
    let mut trial = Trial::default();
    trial.dress(&Places::of(&lamp), &[target("Foot")], &kept.look);
    let (foot, _) = seen(&lamp, trial.changes(), FOOT);
    assert_eq!(foot.tint, Some(Tint([10, 20, 30])));
    let folder = home.folder();
    let variants = Variants::of(&folder).unwrap();
    let chair = home.path("project/seats/chair.glb");
    let variant = variants.keep(&chair, "Silky", trial.changes()).unwrap();
    let path = variants.root().join("kassets/variants");
    let path = path.join(format!("{}.toml", variant.file));
    let before = fs::read(&path).unwrap();

    let red = Settings {
        tint: Some(Said::To(Tint([255, 0, 0]))),
        ..Settings::default()
    };
    let over = looks.keep_over(&kept, &Appearance::new(red, [])).unwrap();
    let is_same = || {
        assert_eq!(fs::read(&path).unwrap(), before);
        let again = Variants::of(&folder).unwrap().open(&variant.file).unwrap();
        assert_eq!(&again.changes, trial.changes());
    };
    is_same();
    looks.delete(&over).unwrap();
    is_same();
}

#[test]
fn the_texture_inside_a_model_goes_with_its_look() {
    let home = Home::new();
    let chair = chair();
    let project = home.project();
    let taken = home.take(&chair, &Changes::default(), WOOD);
    assert_eq!(taken.lost, [] as [String; 0]);
    // A file of the user, with what is only tried: the look says where it is.
    let [folder] = &home.names_in(PICTURES)[..] else {
        panic!("{:?}", home.names_in(PICTURES))
    };
    assert!(folder.starts_with("wood-color-"), "{folder}");
    let three = ["wood_color.png", "wood_metallic.png", "wood_roughness.png"];
    let place = home.path(PICTURES).join(folder);
    assert_eq!(home.names_in(&format!("{PICTURES}/{folder}")), three);
    let worn = taken.look.settings().texture.clone().unwrap();
    let worn = worn.value().unwrap().files()[&Role::Colour].clone();
    assert!(worn.is_elsewhere() && Path::new(worn.path()) == place.join("wood_color.png"));
    let there = |name: &str| fs::read(place.join(name)).unwrap();
    // A picture that has nothing to be changed keeps its bytes.
    assert_eq!(there("wood_color.png"), picture(green));
    let rough = pixels(&there("wood_roughness.png")).into_rgb8();
    let metal = pixels(&there("wood_metallic.png")).into_rgb8();
    let own = pixels(&picture(packed)).into_rgb8();
    for (x, y, pixel) in own.enumerate_pixels() {
        // The roughness was multiplied by a half.
        let half = f64::from(pixel.0[1]) / 2.0;
        assert!((f64::from(rough.get_pixel(x, y).0[0]) - half).abs() <= 1.0);
        assert_eq!(metal.get_pixel(x, y).0[0], pixel.0[2]);
    }

    // The same look again writes nothing more.
    assert_eq!(
        home.take(&chair, &Changes::default(), WOOD).look,
        taken.look
    );
    assert_eq!(home.names_in(PICTURES).len(), 1);

    // Put on a model that has none of these pictures: nothing of the project has changed yet.
    let lamp = lamp();
    let places = Places::of(&lamp);
    let mut trial = Trial::default();
    trial.dress(&places, &[target("Shade")], &taken.look);
    assert_eq!(home.project(), project);

    // They are in the project once a variant that wears it is kept, and not any more when it is undone.
    let variants = Variants::of(&home.folder()).unwrap();
    let model = home.path("project/seats/chair.glb");
    let variant = variants.keep(&model, "Wooden", trial.changes()).unwrap();
    assert_eq!(home.names(&variant.copied[0].folder()), three);
    variants.take_back_kept(&variant, None, &[]).unwrap();
    assert_eq!(home.project(), project);

    // So they are with the look.
    let looks = home.looks();
    let kept = looks.keep("Wood", &taken.look).unwrap();
    assert_eq!(home.names(&kept.copied[0].folder()), three);
    let mut trial = Trial::default();
    let look = looks.open(&kept.file).unwrap().look;
    trial.dress(&places, &[target("Shade")], &look);
    let on_lamp = places.looks(trial.changes());
    let limits = Limits::default();
    let seen = as_seen(&lamp, &on_lamp, &home.folder(), &limits).unwrap();
    let shade = seen.model.materials.iter().find(|it| {
        it.base_color_map.is_some() && it.roughness_map.is_some() && it.metallic_map.is_some()
    });
    let shade = shade.expect("the shade wears the three pictures");
    let texture = &seen.model.textures[shade.base_color_map.as_ref().unwrap().texture];
    let bytes = match &texture.source {
        TextureSource::File(path) => fs::read(path).unwrap(),
        TextureSource::Embedded(bytes) => bytes.to_vec(),
        TextureSource::Missing(name) => panic!("{name} is missing"),
    };
    assert_eq!(
        pixels(&bytes).into_rgb8(),
        pixels(&picture(green)).into_rgb8()
    );

    // With a setting over it, the picture is not carried for nothing.
    let mut changes = Changes::default();
    let settings = Settings {
        roughness: share(0.1),
        metallic: share(0.2),
        ..Settings::default()
    };
    changes.put(target("Wood"), settings);
    let taken = home.take(&chair, &changes, WOOD);
    let worn = taken.look.settings().texture.clone().unwrap();
    let files = worn.value().unwrap().files().clone();
    assert_eq!(files.into_keys().collect::<Vec<_>>(), [Role::Colour]);
    assert_eq!(taken.look.settings().roughness, share(0.1));
}

// ---------------------------------------------------------------- what is around

#[test]
fn a_look_without_a_home_takes_no_picture() {
    let home = Home::new();
    let project = home.project();
    let chair = chair();
    let looks = Places::of(&chair).looks(&Changes::default());
    let take = |material| home.looks().take(&chair, &looks, piece(material), None);
    assert!(matches!(take(WOOD), Err(LookError::NoHome)));
    // One that needs none is taken.
    assert!(take(LEGS).is_ok());
    assert_eq!(home.project(), project);
}

#[test]
fn a_texture_from_elsewhere_is_copied_with_its_look() {
    let home = Home::new();
    let looks = home.looks();
    let wool = Settings {
        texture: worn(&home.folder(), &home.path("away/wool_color.png")),
        ..Settings::default()
    };
    let wool = Appearance::new(wool, []);
    let kept = looks.keep("Wool", &wool).unwrap();
    assert_eq!((kept.copied.len(), home.names(TEXTURES).len()), (1, 1));
    // The one that is read is in the project.
    let texture = looks.open(&kept.file).unwrap().look;
    let texture = texture.settings().texture.clone().unwrap().value().unwrap();
    assert!(!texture.files()[&Role::Colour].is_elsewhere());

    // Something else wears the copy: it stays when the look is taken back.
    let again = looks.keep("Wool again", &wool).unwrap();
    assert!(again.copied.is_empty());
    looks.take_back_kept(&kept, None, &[]).unwrap();
    assert_eq!(home.names(TEXTURES).len(), 1);
    looks.take_back_kept(&again, None, &[]).unwrap();

    // Alone, it leaves nothing.
    let home = Home::new();
    let looks = home.looks();
    let wool = Settings {
        texture: worn(&home.folder(), &home.path("away/wool_color.png")),
        ..Settings::default()
    };
    let wool = Appearance::new(wool, []);
    let kept = looks.keep("Wool", &wool).unwrap();
    looks.take_back_kept(&kept, None, &[]).unwrap();
    assert!(!home.path("project/kassets").exists());

    // A picture that is gone: nothing is written.
    fs::remove_file(home.path("away/wool_color.png")).unwrap();
    let why = looks.keep("Wool", &wool).unwrap_err();
    assert!(matches!(why, LookError::Texture(..)), "{why}");
    assert!(!home.path("project/kassets").exists());
}

#[test]
fn a_copy_that_a_look_wears_stays_without_its_variant() {
    let home = Home::new();
    let wool = Settings {
        texture: worn(&home.folder(), &home.path("away/wool_color.png")),
        ..Settings::default()
    };
    let mut changes = Changes::default();
    changes.put(target("Seat"), wool.clone());
    let variants = Variants::of(&home.folder()).unwrap();
    let chair = home.path("project/seats/chair.glb");
    let variant = variants.keep(&chair, "Wool", &changes).unwrap();
    assert_eq!(variant.copied.len(), 1);
    let wool = Appearance::new(wool, []);
    home.looks().keep("Wool", &wool).unwrap();
    variants.take_back_kept(&variant, None, &[]).unwrap();
    assert_eq!(home.names(TEXTURES).len(), 1);
}

#[test]
fn a_copied_look_goes_from_one_window_to_another() {
    let home = Home::new();
    let text = home.looks().to_text(&silk(&home)).unwrap();
    assert!(text.starts_with("# "), "{text}");
    assert_eq!(home.looks().of_text(&text), Some(silk(&home)));
    let changed = text.replace('\n', "\r\n");
    assert_eq!(home.looks().of_text(&changed), Some(silk(&home)));

    // In another project, the pictures are where they were.
    let away = home.open("away");
    let looks = KeptLooks::of(&away).unwrap();
    let there = looks.of_text(&text).unwrap();
    let texture = there.settings().texture.clone().unwrap().value().unwrap();
    let real = texture.files()[&Role::Colour].locate(&away).unwrap();
    assert_eq!(real, home.path("project/silk_color.png"));

    // Anything else is not a look, and nothing is said of it.
    let (first, rest) = text.split_once('\n').unwrap();
    let other = |line: &str| {
        let lines = rest.lines().filter(|it| !it.starts_with("folder"));
        let lines: Vec<&str> = [first, line].into_iter().chain(lines).collect();
        lines.join("\n")
    };
    assert!(home.looks().of_text(&other("folder = \"/a\"")).is_some());
    for text in [
        String::new(),
        "a word".to_owned(),
        rest.to_owned(),
        first.to_owned(),
        format!("{first}\n]["),
        format!("{text}\n# {}", "a".repeat(64 << 10)),
        other(""),
        other("folder = 3"),
        other("folder = \"seats\""),
        other("folder = \"/a/../b\""),
        text.replace("version = 1", "version = 2"),
    ] {
        let text = &text;
        assert_eq!(home.looks().of_text(text), None, "{text:.200}");
    }
}

#[test]
fn a_wrong_look_is_said_and_never_guessed() {
    let home = Home::new();
    let looks = home.looks();
    // What is wrong is left out, and the rest is there.
    let text = "name = \"Half\"\nroughness = 3\ntint = \"#010203\"\nhidden = true\n";
    home.by_hand("half.toml", text);
    let half = looks.open("half").unwrap();
    assert_eq!(half.wrong.len(), 1);
    assert_eq!(half.wrong[0].to_string(), "`roughness` is not from 0 to 1");
    let settings = half.look.settings();
    assert!(settings.roughness.is_none() && !settings.hidden);
    assert_eq!(settings.tint, Some(Said::To(Tint([1, 2, 3]))));

    let large = format!("name = \"Large\"\n# {}", "a".repeat(64 << 10));
    for (file, text) in [
        ("large.toml", large.as_str()),
        ("later.toml", "version = 2\nname = \"Later\"\n"),
        ("nameless.toml", "tint = \"#010203\"\n"),
        ("wrong.toml", "name = "),
    ] {
        home.by_hand(file, text);
    }
    std::os::unix::fs::symlink(
        home.path("away/wool_color.png"),
        home.path("project").join(LOOKS).join("link.toml"),
    )
    .unwrap();
    let listed = looks.list().unwrap();
    assert_eq!(listed.looks.len(), 1);
    let unread: Vec<&KeptError> = listed.unread.iter().map(|(_, why)| why).collect();
    assert!(
        matches!(
            unread[..],
            [
                KeptError::Text(TextError::TooLarge),
                KeptError::Text(TextError::Newer(2)),
                KeptError::Link(_),
                KeptError::Text(TextError::NotUnderstood(_)),
                KeptError::Text(TextError::NotUnderstood(_)),
            ]
        ),
        "{unread:?}"
    );
    for name in ["", " ", "a\nb"] {
        let why = looks.keep(name, &Appearance::default()).unwrap_err();
        assert!(matches!(why, LookError::Kept(KeptError::NotAName)));
    }
    for file in ["../half", "none", ".half", ""] {
        let why = looks.open(file).unwrap_err();
        assert!(matches!(why, KeptError::NotThere), "{file}: {why}");
    }
}
