//! The renderer, on the demo chair and on small models.

use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use kassets_core::model::{Bounds, Channel, Material, Surface, Transparency};
use kassets_core::solids::grouped;
use kassets_core::{Folder, Limits, Model, read_model};
use kassets_render::{
    Background, Beside, COLOR_FORMAT, Camera, Error, EyeLevel, Filter, Gpu, Growth, Picture,
    Prepared, Reference, Renderer, Request, View, Viewpoint,
};

use crate::compare::{self, Difference};
use crate::gpu;
use crate::shapes::{block, map, model, prepare, quad, sphere, texture, wide_texture};

/// A grey that is lit is lighter than this.
const BLACK: u8 = 40;

pub fn chair() -> Prepared {
    chair_and_model().0
}

pub fn chair_and_model() -> (Prepared, Model) {
    let folder = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let limits = Limits::default();
    let opened = Folder::open(&folder).unwrap();
    let read = read_model(&opened, &folder.join("chair.glb"), &limits).unwrap();
    let start = Instant::now();
    let prepared = Prepared::new(&opened, &read.model, &limits);
    println!("the chair is prepared in {:?}", start.elapsed());
    assert_eq!(prepared.findings, []);
    (prepared, read.model)
}

fn renderer(gpu: &Gpu) -> Renderer {
    Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap()
}

/// Making a renderer takes seconds with a driver that draws with the processor: the tests share
/// one.
pub static SHARED: LazyLock<Mutex<Renderer>> = LazyLock::new(|| Mutex::new(renderer(&GPU)));
pub static GPU: LazyLock<Gpu> = LazyLock::new(gpu);

pub fn draw(prepared: &Prepared, request: &Request) -> Picture {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    draw_with(&mut shared, prepared, request)
}

/// Several pictures of one model, whose light is only looked for once.
fn draw_each(prepared: &Prepared, requests: impl IntoIterator<Item = Request>) -> Vec<Picture> {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    let scene = shared.upload(prepared).unwrap();
    assert_eq!(scene.findings, []);
    let requests = requests.into_iter();
    requests
        .map(|request| shared.picture(&scene, &request).unwrap())
        .collect()
}

fn draw_with(renderer: &mut Renderer, prepared: &Prepared, request: &Request) -> Picture {
    let scene = renderer.upload(prepared).unwrap();
    assert_eq!(scene.findings, []);
    renderer.picture(&scene, request).unwrap()
}

pub fn three_quarters(bounds: Option<Bounds>, width: u32, height: u32) -> Request {
    let aspect = width as f32 / height as f32;
    let camera = Camera::named(View::ThreeQuarters, &bounds.unwrap(), aspect);
    Request::new(camera, width, height)
}

/// A camera that looks at a point from the front.
pub fn in_front(target: Vec3, distance: f32) -> Camera {
    Camera {
        target,
        yaw: 0.0,
        pitch: 0.0,
        distance,
        field_of_view: 30.0,
    }
}

pub fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    picture.rgba.as_chunks::<4>().0[(y * picture.width + x) as usize]
}

pub fn largest_difference(a: &Picture, b: &Picture) -> u8 {
    Difference::between(a, b).unwrap().largest
}

pub fn grey(value: f32) -> Material {
    Material {
        base_color: Vec3::splat(value),
        ..Material::default()
    }
}

/// The texture is the one of a window that shares another format of texture, on another device.
#[test]
fn the_same_request_gives_the_same_image() {
    let prepared = chair();
    let mut request = three_quarters(prepared.bounds, 200, 160);
    request.grid = true;
    let shown = gpu();
    let command_line = draw_with(&mut renderer(&shown), &prepared, &request);
    let again = draw(&prepared, &request);
    assert_eq!(largest_difference(&command_line, &again), 0);

    let format = wgpu::TextureFormat::Bgra8Unorm;
    let mut window = Renderer::new(&shown.device, &shown.queue, format).unwrap();
    let scene = window.upload(&prepared).unwrap();
    // The window has drawn other pictures before.
    let mut other = request;
    other.camera.yaw += 70.0;
    other.light.yaw += 20.0;
    other.background = Background::Transparent;
    other.width = 90;
    window.picture(&scene, &other).unwrap();
    let texture = shown.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shared with the window"),
        size: wgpu::Extent3d {
            width: request.width,
            height: request.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    window.draw(&scene, &request, &view).unwrap();
    let window = Picture::read(&shown.device, &shown.queue, &texture).unwrap();
    // Only the last rounding, done by the card or by the shader, may not be the same.
    assert!(largest_difference(&command_line, &window) <= 1);
}

#[test]
fn a_lost_device_then_a_new_one_gives_the_same_picture() {
    let prepared = chair();
    let request = three_quarters(prepared.bounds, 160, 160);
    let lost = gpu();
    let before = draw_with(&mut renderer(&lost), &prepared, &request);
    lost.device.destroy();
    drop(lost);
    let after = draw_with(&mut renderer(&gpu()), &prepared, &request);
    assert_eq!(largest_difference(&before, &after), 0);
}

/// Why a device with less than what the pictures need draws nothing: the one of a window is not opened by
/// the renderer.
fn refused() -> Error {
    let backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        // As `Gpu::open`: the other tests open devices meanwhile.
        flags: wgpu::InstanceFlags::from_build_config() - wgpu::InstanceFlags::DEBUG,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapters = pollster::block_on(instance.enumerate_adapters(backends));
    let software =
        |adapter: &&wgpu::Adapter| adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    let adapter = adapters.iter().find(software).unwrap();
    let less = wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits {
            max_bind_groups: 2,
            ..wgpu::Limits::downlevel_defaults()
        },
        ..Default::default()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&less)).unwrap();
    Renderer::new(&device, &queue, COLOR_FORMAT).err().unwrap()
}

#[test]
fn a_device_that_lacks_something_is_an_error() {
    let error = refused();
    assert!(matches!(error, Error::Unsupported { .. }), "{error}");
}

#[test]
fn an_error_of_the_device_is_one_line() {
    let error = refused();
    let said = error.to_string();
    assert!(!said.contains(['\n', '\t']), "{said}");
    assert!(
        said.contains("max_bind_groups") || said.contains("bind group"),
        "{said}"
    );
    assert!(!said.contains("Caused by"), "{said}");
    // All that the library says is for the error output.
    let whole = error.whole().expect("there is more");
    assert!(
        whole.contains("Caused by") && whole.lines().count() > 2,
        "{whole}"
    );
}

#[test]
fn two_objects_keep_their_real_ratio() {
    let camera = in_front(Vec3::new(0.0, 0.4, 0.0), 5.0);
    let mut request = Request::new(camera, 400, 400);
    request.background = Background::Transparent;
    request.shadow = false;
    let seen = |height: f32| {
        let thin = block(Vec3::new(-0.2, 0.0, -0.001), Vec3::new(0.2, height, 0.001));
        let picture = draw(&prepare(&model([(thin, grey(0.5))])), &request);
        let opaque = |at: u32| u32::from(pixel(&picture, 200, at)[3]);
        (0..400).map(opaque).sum::<u32>() as f32 / 255.0
    };
    let (small, large) = (seen(0.4), seen(0.8));
    let expected = 0.8 / (2.0 * 5.0 * 15_f32.to_radians().tan()) * 400.0;
    assert!((large - expected).abs() < 1.0, "{large}, not {expected}");
    assert!((large - small * 2.0).abs() < 1.0, "{small} and {large}");
}

#[test]
fn glass_shows_what_is_behind_it() {
    let glass = |color, opacity, transmission| Material {
        base_color: color,
        opacity,
        transmission,
        roughness: 0.05,
        transparency: if transmission > 0.0 {
            Transparency::Opaque
        } else {
            Transparency::Blend
        },
        double_sided: true,
        ..Material::default()
    };
    let red = Material {
        base_color: Vec3::new(0.7, 0.03, 0.03),
        ..Material::default()
    };
    let white = grey(0.8);
    let through = |glass: &Material, behind: &Material| {
        let card = quad(Vec3::new(0.0, 0.5, -0.5), Vec3::X, Vec3::Y * 0.5);
        let pane = quad(Vec3::new(0.0, 0.5, 0.0), Vec3::X * 0.3, Vec3::Y * 0.5);
        let made = model([(pane, glass.clone()), (card, behind.clone())]);
        let camera = in_front(Vec3::new(0.0, 0.5, 0.0), 3.0);
        let picture = draw(&prepare(&made), &Request::new(camera, 200, 200));
        // In the middle through the pane, on its side without it.
        (pixel(&picture, 100, 100), pixel(&picture, 40, 100))
    };

    let half = glass(Vec3::splat(0.5), 0.5, 0.0);
    let ([r, g, _, _], [bare, ..]) = through(&half, &red);
    assert!(r > g + 40, "the red is not seen: {r} {g}");
    assert!(r + 10 < bare, "the pane is not seen: {r} {bare}");
    let ([r, g, b, _], _) = through(&half, &white);
    assert!(r.abs_diff(g) < 3 && g.abs_diff(b) < 3, "{r} {g} {b}");

    let green = glass(Vec3::new(0.3, 0.9, 0.4), 1.0, 1.0);
    let ([r, g, _, _], [bare, ..]) = through(&green, &white);
    assert!(g > r + 40, "the glass has no colour: {r} {g}");
    assert!(g + 40 > bare, "the glass is dark: {g} {bare}");
}

#[test]
fn a_texture_larger_than_the_card_accepts_is_reduced_and_reported() {
    let longest = gpu().device.limits().max_texture_dimension_2d;
    let draw = |width: u32| {
        let material = Material {
            base_color: Vec3::ZERO,
            emissive: Vec3::ONE,
            emissive_map: Some(map(0, Channel::Rgb)),
            roughness: 1.0,
            ..Material::default()
        };
        let mut made = model([(quad(Vec3::Y, Vec3::X, Vec3::Y), material)]);
        made.textures = vec![wide_texture(width, 2, |_, _| [200, 90, 30, 255])];
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        let scene = shared.upload(&prepare(&made)).unwrap();
        let mut request = Request::new(in_front(Vec3::Y, 1.2), 64, 64);
        request.shadow = false;
        (shared.picture(&scene, &request).unwrap(), scene.findings)
    };
    let (expected, findings) = draw(longest);
    assert_eq!(findings, []);
    let (reduced, findings) = draw(longest + 2);
    assert_eq!(findings.len(), 1);
    let sizes = format!("{} x 2 is too large", grouped(u64::from(longest + 2)));
    let shown = format!("shown at {} x 1", grouped(u64::from(longest / 2 + 1)));
    let what = &findings[0].what;
    assert!(what.contains(&sizes) && what.contains(&shown), "{what}");
    assert!(largest_difference(&reduced, &expected) <= 1);
}

#[test]
fn sharp_pixels_stay_sharp() {
    // Its own light, so that nothing but the texture changes across it.
    let material = Material {
        base_color: Vec3::ZERO,
        emissive: Vec3::ONE,
        emissive_map: Some(map(0, Channel::Rgb)),
        roughness: 1.0,
        ..Material::default()
    };
    let square = quad(Vec3::Y, Vec3::X, Vec3::Y);
    let mut made = model([(square, material)]);
    made.textures = vec![texture(8, |x, y| {
        let value = if (x + y) % 2 == 0 { 220 } else { 60 };
        [value, value, value, 255]
    })];
    let prepared = prepare(&made);
    let picture = |textures, distance| {
        let mut request = Request::new(in_front(Vec3::Y, distance), 256, 256);
        request.textures = textures;
        request.shadow = false;
        draw(&prepared, &request)
    };
    // The share of the pixels that have one of the two colours.
    let flat = |picture: &Picture| {
        let near = |[value, ..]: &[u8; 4]| value.abs_diff(220) < 12 || value.abs_diff(60) < 12;
        let pixels = picture.rgba.as_chunks::<4>().0;
        pixels.iter().filter(|pixel| near(pixel)).count() as f32 / pixels.len() as f32
    };
    let (sharp, smooth) = (picture(Filter::Sharp, 1.2), picture(Filter::Smooth, 1.2));
    let (sharp, smooth) = (flat(&sharp), flat(&smooth));
    println!("flat: {sharp} when sharp, {smooth} when smooth");
    assert!(sharp > 0.93, "{sharp}");
    assert!(smooth < 0.5, "{smooth}");

    // From afar a pixel of the picture covers several of the texture: nothing glitters.
    let (sharp, smooth) = (
        picture(Filter::Sharp, 150.0),
        picture(Filter::Smooth, 150.0),
    );
    assert!(largest_difference(&sharp, &smooth) <= 1);
}

#[test]
fn a_mirrored_part_is_not_inside_out() {
    // The same object, made as it is or as the reflection of its reflection.
    let whole = |mirror: f32| {
        let steps = [
            (Vec3::new(-0.5, 0.0, -0.3), Vec3::new(0.5, 0.3, 0.3)),
            (Vec3::new(0.1, 0.3, -0.2), Vec3::new(0.4, 0.8, 0.2)),
        ];
        let things = steps.map(|(low, high)| {
            let (a, b) = (low.x * mirror, high.x * mirror);
            let low = Vec3::new(a.min(b), low.y, low.z);
            let high = Vec3::new(a.max(b), high.y, high.z);
            (block(low, high), grey(0.5))
        });
        let mut made = model(things);
        for part in &mut made.parts {
            part.world = Mat4::from_scale(Vec3::new(mirror, 1.0, 1.0));
        }
        let prepared = prepare(&made);
        let request = three_quarters(prepared.bounds, 256, 256);
        draw(&prepared, &request)
    };
    let difference = Difference::between(&whole(1.0), &whole(-1.0)).unwrap();
    assert!(difference.is_tolerated(), "{difference}");
}

/// The colours of a picture can be trusted: those of a material, in full light, are its own.
#[test]
fn a_colour_in_full_light_is_the_one_of_the_material() {
    let colors = [[128, 128, 128], [200, 60, 40], [40, 90, 170], [30, 30, 30]];
    let seen = colors.map(|color: [u8; 3]| {
        let plate = block(Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 0.02, 0.5));
        let material = Material {
            base_color: Vec3::ONE,
            base_color_map: Some(map(0, Channel::Rgb)),
            roughness: 0.9,
            ..Material::default()
        };
        let mut made = model([(plate, material)]);
        let [r, g, b] = color;
        made.textures = vec![texture(1, |_, _| [r, g, b, 255])];
        let prepared = prepare(&made);
        let camera = Camera::named(View::Top, &prepared.bounds.unwrap(), 1.0);
        let picture = draw(&prepared, &Request::new(camera, 64, 64));
        let [r, g, b, _] = pixel(&picture, 32, 32);
        [r, g, b]
    });
    let wanted = colors.as_flattened().iter();
    let near = seen
        .as_flattened()
        .iter()
        .zip(wanted)
        .all(|(a, b)| a.abs_diff(*b) <= 8);
    assert!(near, "{colors:?} are seen as {seen:?}");
}

#[test]
fn a_transparent_background_keeps_only_the_model_and_its_shadow() {
    let block = block(Vec3::new(-0.3, 0.0, -0.3), Vec3::new(0.3, 0.5, 0.3));
    let prepared = prepare(&model([(block, grey(0.5))]));
    let mut request = three_quarters(prepared.bounds, 256, 256);
    request.background = Background::Transparent;
    let with = draw(&prepared, &request);
    request.shadow = false;
    let without = draw(&prepared, &request);
    let seen = |picture: &Picture, some: fn(u8) -> bool| {
        let pixels = picture.rgba.as_chunks::<4>().0.iter();
        pixels.filter(|pixel| some(pixel[3])).count()
    };
    assert_eq!(pixel(&with, 128, 128)[3], 255);
    assert_eq!(pixel(&without, 2, 2), [0; 4]);
    let shadow = seen(&with, |alpha| (20..255).contains(&alpha));
    let edges = seen(&without, |alpha| (20..255).contains(&alpha));
    assert!(shadow > edges + 1000, "{shadow} {edges}");
}

/// Leaves bend the normals of their cards, which then are lit as something that faces the way the
/// normals point.
#[test]
fn a_card_with_bent_normals_is_lit_from_both_sides() {
    let center = Vec3::new(0.0, 0.5, 0.0);
    let leaf = Material {
        double_sided: true,
        roughness: 1.0,
        ..grey(0.5)
    };
    // In front of the card, then behind it.
    let seen = |mut card: Surface, normal: Vec3| {
        card.normals = vec![normal; 4];
        let requests = [0.0, 180.0].map(|yaw| {
            let mut camera = in_front(center, 3.0);
            (camera.yaw, camera.pitch) = (yaw, 30.0);
            let mut request = Request::new(camera, 65, 65);
            request.shadow = false;
            request
        });
        let pictures = draw_each(&prepare(&model([(card, leaf.clone())])), requests);
        [0, 1].map(|side: usize| pixel(&pictures[side], 32, 32)[1])
    };
    for lean in [-0.5, 0.5] {
        let normal = Vec3::new(0.0, 1.0, lean).normalize();
        let bent = seen(quad(center, Vec3::X * 0.3, Vec3::Y * 0.3), normal);
        let up = normal.cross(Vec3::X) * 0.3;
        let facing = seen(quad(center, Vec3::X * 0.3, up), normal);
        println!("leaning by {lean}: {bent:?}, and {facing:?} when the card faces that way");
        let near = bent.iter().zip(facing).all(|(a, b)| a.abs_diff(b) <= 4);
        assert!(near, "{lean}: {bent:?} {facing:?}");
    }
}

#[test]
fn a_cloth_seen_from_behind_is_lit_as_its_front() {
    // Half of a tube: its edges are seen from their side.
    const STEPS: u16 = 12;
    let mut cloth = Surface {
        uv_sets: vec![Vec::new()],
        ..Surface::default()
    };
    for step in 0..=STEPS {
        let share = f32::from(step) / f32::from(STEPS);
        let (sin, cos) = (share * std::f32::consts::PI).sin_cos();
        for height in [0.0, 0.8] {
            cloth
                .positions
                .push(Vec3::new(-cos * 0.4, height, sin * 0.4));
            cloth.normals.push(Vec3::new(-cos, 0.0, sin));
            cloth.uv_sets[0].push(Vec2::new(share, height));
        }
        if step < STEPS {
            let at = u32::from(step) * 2;
            cloth.triangles.push([at, at + 2, at + 3]);
            cloth.triangles.push([at, at + 3, at + 1]);
        }
    }
    let mut turned = cloth.clone();
    for normal in &mut turned.normals {
        *normal = -*normal;
    }
    for triangle in &mut turned.triangles {
        triangle.swap(1, 2);
    }
    let material = Material {
        double_sided: true,
        ..grey(0.6)
    };
    let yaws = [0.0, 60.0, 90.0, 120.0, 180.0, 250.0];
    let [cloth, turned] = [cloth, turned].map(|surface| {
        let prepared = prepare(&model([(surface, material.clone())]));
        let bounds = prepared.bounds.unwrap();
        let from = |yaw| Request::new(Camera::framing(&bounds, yaw, 12.0, 1.0), 256, 256);
        draw_each(&prepared, yaws.map(from))
    });
    for ((yaw, cloth), turned) in yaws.iter().zip(&cloth).zip(&turned) {
        let difference = Difference::between(cloth, turned).unwrap();
        println!("the cloth from {yaw}: {difference}");
        assert!(difference.is_tolerated(), "from {yaw}: {difference}");
    }
}

/// Cards turned every way in a ball, with normals that go out of it.
fn bush() -> Model {
    const LEAVES: u16 = 260;
    let center = Vec3::new(0.0, 0.55, 0.0);
    let mut leaves = Surface {
        uv_sets: vec![Vec::new()],
        ..Surface::default()
    };
    for leaf in 0..LEAVES {
        let leaf = f32::from(leaf);
        let y = 1.0 - (2.0 * leaf + 1.0) / f32::from(LEAVES);
        let (sin, cos) = (leaf * 2.4).sin_cos();
        let level = (1.0 - y * y).sqrt();
        let away = 0.3 + 0.2 * (leaf * 0.618_034).fract();
        let middle = center + Vec3::new(level * cos, y, level * sin) * away;
        let turn = Quat::from_euler(EulerRot::YXZ, leaf * 1.7, leaf * 2.9, leaf * 0.7);
        let card = quad(middle, turn * Vec3::X * 0.05, turn * Vec3::Y * 0.08);
        let first = leaves.positions.len() as u32;
        let out = card.positions.iter().map(|&at| (at - center).normalize());
        leaves.normals.extend(out);
        leaves.positions.extend(card.positions);
        leaves.uv_sets[0].extend(&card.uv_sets[0]);
        let triangles = card.triangles.iter();
        leaves
            .triangles
            .extend(triangles.map(|triangle| triangle.map(|index| index + first)));
    }
    let material = Material {
        double_sided: true,
        roughness: 1.0,
        ..grey(0.6)
    };
    model([(leaves, material)])
}

#[test]
fn a_bush_of_cards_has_no_black_leaf() {
    let prepared = prepare(&bush());
    let bounds = prepared.bounds.unwrap();
    let mut views = View::ALL.map(Viewpoint::Side).to_vec();
    views.push(Viewpoint::EyeLevel(EyeLevel::default(), 35.0));
    let requests = views.iter().map(|view| {
        let mut request = Request::new(view.camera(&bounds, 1.0), 256, 256);
        request.background = Background::Transparent;
        request
    });
    let mut black = Vec::new();
    for (view, picture) in views.iter().zip(draw_each(&prepared, requests)) {
        let mut leaves: Vec<u8> = picture
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] == 255)
            .map(|pixel| pixel[1])
            .collect();
        leaves.sort_unstable();
        let at = |share: usize| leaves[leaves.len() * share / 100];
        let share = leaves.partition_point(|&value| value < BLACK) as f32 / leaves.len() as f32;
        println!(
            "{view:?}: {share} is black; the darkest {}, 1% {}, 5% {}, 25% {}, half {}, 95% {}",
            leaves[0],
            at(1),
            at(5),
            at(25),
            at(50),
            at(95)
        );
        // Deep in the bush the leaves cross each other: a few points are in a true shadow.
        if share > 0.04 {
            black.push((view, share));
        }
    }
    assert!(black.is_empty(), "black leaves: {black:?}");
}

/// Metal then plastic from smooth to rough, glass, bumps and a cutout.
pub fn materials() -> Model {
    let mut things = Vec::new();
    let steps = [0.0, 0.25, 0.5, 0.75, 1.0];
    let row = (0_u8..).zip(steps);
    for (at, roughness) in row {
        let x = f32::from(at) * 0.22 - 0.44;
        let gold = Material {
            base_color: Vec3::new(1.0, 0.76, 0.33),
            metallic: 1.0,
            roughness,
            ..Material::default()
        };
        let plastic = Material {
            base_color: Vec3::new(0.55, 0.05, 0.06),
            roughness,
            ..Material::default()
        };
        things.push((sphere(Vec3::new(x, 0.1, -0.24), 0.1), gold));
        things.push((sphere(Vec3::new(x, 0.1, 0.0), 0.1), plastic));
    }
    let glass = Material {
        base_color: Vec3::new(0.75, 0.93, 0.9),
        transmission: 1.0,
        roughness: 0.0,
        double_sided: true,
        ..Material::default()
    };
    things.push((sphere(Vec3::new(-0.36, 0.1, 0.24), 0.1), glass));
    let bumps = Material {
        base_color: Vec3::new(0.1, 0.25, 0.5),
        roughness: 0.35,
        normal_map: Some(map(0, Channel::Rgb)),
        ..Material::default()
    };
    things.push((sphere(Vec3::new(-0.12, 0.1, 0.24), 0.1), bumps));
    let holes = Material {
        base_color: Vec3::ONE,
        base_color_map: Some(map(1, Channel::Rgb)),
        opacity_map: Some(map(1, Channel::Alpha)),
        transparency: Transparency::Cutout(0.5),
        double_sided: true,
        ..Material::default()
    };
    things.push((sphere(Vec3::new(0.12, 0.1, 0.24), 0.1), holes));
    let chrome = Material {
        base_color: Vec3::splat(0.9),
        metallic: 1.0,
        roughness: 0.02,
        ..Material::default()
    };
    let cube = block(Vec3::new(0.27, 0.0, 0.15), Vec3::new(0.45, 0.18, 0.33));
    things.push((cube, chrome));
    let mut made = model(things);
    made.textures = vec![
        texture(64, |x, y| {
            // A round bump, its green up.
            let across = |at: u32| at as f32 / 31.5 - 1.0;
            let (x, y) = (across(x), across(y));
            let inside = (1.0 - x * x - y * y).max(0.0);
            let slope = Vec3::new(x * inside * 1.6, -y * inside * 1.6, 1.0).normalize();
            let [r, g, b] = slope.to_array().map(|v| (v * 127.5 + 127.5).round() as u8);
            [r, g, b, 255]
        }),
        texture(64, |x, y| {
            let away = (x as f32 - 31.5).hypot(y as f32 - 31.5) - 18.0;
            // Its edge is as soft as a drawing program makes it.
            let there = (away / 4.0 + 0.5).clamp(0.0, 1.0);
            [230, 150, 40, (there * 255.0).round() as u8]
        }),
    ];
    made
}

#[test]
fn a_picture_that_is_slid_is_the_same_beside() {
    let prepared = chair();
    let mut request = three_quarters(prepared.bounds, 240, 160);
    request.grid = true;
    // 40 pixels to the left.
    let slid = Request {
        aside: -0.25,
        ..request
    };
    let pictures = draw_each(&prepared, [request, slid]);
    let [plain, slid] = &pictures[..] else {
        unreachable!()
    };
    let part = |picture: &Picture, from: u32| Picture {
        width: 200,
        height: 160,
        rgba: (0..160 * 200)
            .flat_map(|at| pixel(picture, from + at % 200, at / 200))
            .collect(),
    };
    let apart = Difference::between(&part(plain, 40), &part(slid, 0)).unwrap();
    // The middle of a pixel is rounded otherwise: an edge may be on its other side.
    assert!(apart.changed <= 16, "{apart:?}");
}

#[test]
fn a_ground_that_is_given_is_the_one_of_the_shadow() {
    let block = block(Vec3::new(-0.3, 0.5, -0.3), Vec3::new(0.3, 1.0, 0.3));
    let prepared = prepare(&model([(block, grey(0.5))]));
    let camera = Camera::framing(&prepared.bounds.unwrap(), 25.0, 25.0, 1.5);
    let own = Request::new(camera, 240, 160);
    let lower = Request {
        ground: Some(0.0),
        ..own
    };
    let same = Request {
        ground: Some(0.5),
        ..own
    };
    // One scene, from a ground to the other and back.
    let pictures = draw_each(&prepared, [lower, own, lower, same]);
    let [lower, own, again, same] = &pictures[..] else {
        unreachable!()
    };
    let changed = |one: &Picture, other: &Picture| Difference::between(one, other).unwrap().changed;
    assert!(changed(lower, own) > 100, "{}", changed(lower, own));
    assert_eq!(changed(lower, again), 0);
    // Its own lowest point is the ground it has without one.
    assert_eq!(changed(own, same), 0);
}

#[test]
fn what_is_beside_a_model_does_not_change_it() {
    for (side, reference) in [(1.0, Reference::Person), (0.1, Reference::Can)] {
        let low = Vec3::new(-0.5, 0.0, -0.5) * side;
        let block = block(low, Vec3::new(0.5, 1.0, 0.5) * side);
        let prepared = prepare(&model([(block, grey(0.5))]));
        let model = prepared.bounds.unwrap();
        let beside = Beside::of(&model);
        assert_eq!(beside.reference, reference);
        let around = model.and(beside.bounds());
        let camera = Camera::framing(&around, 10.0, 15.0, 1.5);
        let alone = Request::new(camera, 360, 240);
        let with = |shown: f32, shadow: bool| Request {
            beside: Some(Beside { shown, ..beside }),
            shadow,
            ..alone
        };
        let bare = Request {
            shadow: false,
            ..alone
        };
        let shape = Request {
            background: Background::Transparent,
            ..bare
        };
        let requests = [
            alone,
            with(0.0, true),
            with(0.5, true),
            with(1.0, true),
            bare,
            with(0.5, false),
            with(1.0, false),
            shape,
            alone,
        ];
        let pictures = draw_each(&prepared, requests);
        let [
            alone,
            gone,
            half,
            there,
            bare,
            half_figure,
            no_shadow,
            shape,
            after,
        ] = &pictures[..]
        else {
            unreachable!()
        };
        assert_eq!(largest_difference(alone, gone), 0);
        // Nothing of it is left once it is gone.
        assert_eq!(largest_difference(alone, after), 0);

        let pixels = |picture: &Picture| picture.rgba.as_chunks::<4>().0.to_vec();
        let changed = |one: &Picture, other: &Picture| {
            let pairs = pixels(one).into_iter().zip(pixels(other));
            let differ = |(a, b): ([u8; 4], [u8; 4])| (0..4).any(|i| a[i].abs_diff(b[i]) > 2);
            pairs.map(differ).collect::<Vec<bool>>()
        };
        let count = |changed: &[bool]| changed.iter().filter(|changed| **changed).count();
        let figure = changed(bare, no_shadow);
        let all = changed(alone, there);
        assert!(count(&figure) > 1000, "{reference:?}: {}", count(&figure));
        // Its shadow on the ground is its own.
        let more = count(&all) - count(&figure);
        assert!(more > 300, "{reference:?}: {more} pixels of shadow");
        // Neither of them is on the model.
        let whole = pixels(shape).into_iter().map(|pixel| pixel[3] == 255);
        let on_model = whole.zip(&all).filter(|(whole, all)| *whole && **all);
        assert_eq!(on_model.count(), 0, "{reference:?}");

        // Half there, it is between the two pictures. Its shadow is looked at where it is not
        // behind it: half of both can be darker than each.
        let is_between = |from: &Picture, to: &Picture, half: &Picture, apart: &[bool]| {
            let (from, to, half) = (pixels(from), pixels(to), pixels(half));
            (0..half.len()).filter(|at| !apart[*at]).all(|at| {
                (0..3).all(|channel| {
                    let [from, to, half] = [&from, &to, &half].map(|all| all[at][channel]);
                    (from.min(to).saturating_sub(3)..=from.max(to).saturating_add(3))
                        .contains(&half)
                })
            })
        };
        let nowhere = vec![false; figure.len()];
        assert!(is_between(bare, no_shadow, half_figure, &nowhere));
        assert!(is_between(alone, there, half, &figure));
        assert!(largest_difference(alone, half) > 10);
        assert!(largest_difference(there, half) > 10);
    }
}

/// A model on its way to its size is drawn as the one of that size, beside something that does not grow.
#[test]
fn a_model_that_grows_is_the_larger_one() {
    let (low, high) = (Vec3::new(0.2, 0.1, -0.3), Vec3::new(0.7, 1.0, 0.2));
    let of = |by: f32| prepare(&model([(block(low * by, high * by), grey(0.5))]));
    let (small, large) = (of(1.0), of(1.8));
    let [own, wanted] = [&small, &large].map(|prepared| prepared.bounds.unwrap());
    let foot = |bounds: &Bounds| (bounds.min + bounds.size() / 2.0).with_y(bounds.min.y);
    let (there, here) = (Beside::of(&own), Beside::of(&wanted));
    assert_eq!(there.reference, here.reference);
    let camera = Camera::framing(&wanted.and(here.bounds()), 25.0, 15.0, 1.5);
    let expected = Request {
        beside: Some(here),
        ..Request::new(camera, 360, 240)
    };
    let as_it_is = Request {
        beside: Some(there),
        ..expected
    };
    let grown = Request {
        growth: Growth {
            by: 1.8,
            from: foot(&own),
            to: foot(&wanted),
            apart: here.place - there.place,
        },
        ..as_it_is
    };
    let expected = draw(&large, &expected);
    let pictures = draw_each(&small, [grown, as_it_is]);
    let [grown, as_it_is] = &pictures[..] else {
        unreachable!()
    };
    let apart = Difference::between(&expected, grown).unwrap();
    // The middle of a pixel is rounded otherwise: an edge may be on its other side.
    assert!(apart.above[1] <= 60, "{apart:?}");
    assert!(Difference::between(&expected, as_it_is).unwrap().above[1] > 5000);
}

/// The kept pictures hold it to what it was. Here, nothing of the light of the inside stays in it.
#[test]
fn the_usual_light_does_not_change() {
    let prepared = chair();
    let usual = three_quarters(prepared.bounds, 200, 160);
    assert_eq!(usual.inside, 0.0);
    let lit = |inside| Request { inside, ..usual };
    let requests = [usual, lit(1.0), usual, lit(0.5), usual];
    let pictures = draw_each(&prepared, requests);
    let [before, inside, after, between, last] = &pictures[..] else {
        panic!("a picture for each");
    };
    assert!(before == after && before == last);
    assert!(*before == draw(&prepared, &usual));
    for (one, other) in [(before, inside), (before, between), (between, inside)] {
        assert!(largest_difference(one, other) > 4);
    }
}

#[test]
fn the_materials_look_like_the_kept_picture() {
    let prepared = prepare(&materials());
    let mut request = three_quarters(prepared.bounds, 384, 256);
    request.camera.yaw = 0.0;
    request.camera.pitch = 32.0;
    let picture = draw(&prepared, &request);
    compare::assert_looks_like_the_kept("materials", &picture);
}

#[test]
fn the_chair_looks_like_the_kept_picture() {
    let prepared = chair();
    let request = three_quarters(prepared.bounds, 384, 384);
    let picture = draw(&prepared, &request);
    compare::assert_looks_like_the_kept("chair", &picture);
}

#[test]
fn how_long_a_picture_takes() {
    let gpu = gpu();
    let prepared = chair();
    let start = Instant::now();
    let mut renderer = renderer(&gpu);
    println!("{}: a renderer in {:?}", gpu.adapter.name, start.elapsed());
    let start = Instant::now();
    let scene = renderer.upload(&prepared).unwrap();
    println!("the chair is sent in {:?}", start.elapsed());
    let mut request = three_quarters(prepared.bounds, 1280, 800);
    let start = Instant::now();
    renderer.picture(&scene, &request).unwrap();
    println!("the first picture at 1280 x 800: {:?}", start.elapsed());
    for _ in 0..3 {
        request.camera.yaw += 3.0;
        let start = Instant::now();
        renderer.picture(&scene, &request).unwrap();
        println!("the next one: {:?}", start.elapsed());
    }
    let cube = prepare(&model([(block(Vec3::ZERO, Vec3::ONE), grey(0.5))]));
    let scene = renderer.upload(&cube).unwrap();
    let small = three_quarters(cube.bounds, 64, 64);
    for name in ["first", "next"] {
        let start = Instant::now();
        renderer.picture(&scene, &small).unwrap();
        println!("the {name} of a cube at 64 x 64: {:?}", start.elapsed());
    }
}
