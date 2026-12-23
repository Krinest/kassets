//! The renderer, on the demo chair and on small models.

use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use glam::{Mat4, Vec3};
use kassets_core::model::{Bounds, Channel, Material, Transparency};
use kassets_core::{Folder, Limits, Model, read_model};
use kassets_render::{
    Background, COLOR_FORMAT, Camera, Filter, Gpu, Picture, Prepared, Renderer, Request, View,
};

use crate::compare::{self, Difference};
use crate::gpu;
use crate::shapes::{block, map, model, prepare, quad, sphere, texture};

fn chair() -> Prepared {
    let folder = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let limits = Limits::default();
    let opened = Folder::open(&folder).unwrap();
    let read = read_model(&opened, &folder.join("chair.glb"), &limits).unwrap();
    let start = Instant::now();
    let prepared = Prepared::new(&opened, &read.model, &limits);
    println!("the chair is prepared in {:?}", start.elapsed());
    assert_eq!(prepared.findings, []);
    prepared
}

fn renderer(gpu: &Gpu) -> Renderer {
    Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap()
}

/// Making a renderer takes seconds with a driver that draws with the processor: the tests share
/// one.
static SHARED: LazyLock<Mutex<Renderer>> = LazyLock::new(|| Mutex::new(renderer(&gpu())));

fn draw(prepared: &Prepared, request: &Request) -> Picture {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    draw_with(&mut shared, prepared, request)
}

fn draw_with(renderer: &mut Renderer, prepared: &Prepared, request: &Request) -> Picture {
    let scene = renderer.upload(prepared).unwrap();
    assert_eq!(scene.findings, []);
    renderer.picture(&scene, request).unwrap()
}

fn three_quarters(bounds: Option<Bounds>, width: u32, height: u32) -> Request {
    let aspect = width as f32 / height as f32;
    let camera = Camera::named(View::ThreeQuarters, &bounds.unwrap(), aspect);
    Request::new(camera, width, height)
}

/// A camera that looks at a point from the front.
fn in_front(target: Vec3, distance: f32) -> Camera {
    Camera {
        target,
        yaw: 0.0,
        pitch: 0.0,
        distance,
        field_of_view: 30.0,
    }
}

fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    picture.rgba.as_chunks::<4>().0[(y * picture.width + x) as usize]
}

fn largest_difference(a: &Picture, b: &Picture) -> u8 {
    Difference::between(a, b).unwrap().largest
}

fn grey(value: f32) -> Material {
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

/// Metal then plastic from smooth to rough, glass, bumps and a cutout.
fn materials() -> Model {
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

/// TO REMOVE: pictures to look at.
#[test]
fn look() {
    let gpu = gpu();
    let _ = std::panic::catch_unwind(how_long_a_picture_takes);
    let _ = std::panic::catch_unwind(the_chair_looks_like_the_kept_picture);
    let _ = std::panic::catch_unwind(the_materials_look_like_the_kept_picture);
    let folder =
        Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../target/image-tests");
    std::fs::create_dir_all(&folder).unwrap();
    let mut renderer = renderer(&gpu);
    let mut save =
        |renderer: &mut Renderer, scene: &kassets_render::Scene, name: &str, request: Request| {
            let picture = renderer.picture(scene, &request).unwrap();
            compare::write(&folder.join(format!("look-{name}.png")), &picture);
        };
    let prepared = chair();
    let bounds = prepared.bounds.unwrap();
    let scene = renderer.upload(&prepared).unwrap();
    let base = three_quarters(prepared.bounds, 1024, 1024);
    save(&mut renderer, &scene, "three-quarters", base);
    let close = Camera {
        target: Vec3::new(0.05, 0.45, 0.1),
        yaw: 30.0,
        pitch: 28.0,
        distance: 0.75,
        field_of_view: 32.0,
    };
    let mut r = Request {
        camera: close,
        ..base
    };
    save(&mut renderer, &scene, "seat-smooth", r);
    let nearer = Camera {
        target: Vec3::new(0.1, 0.45, 0.15),
        distance: 0.05,
        ..close
    };
    r.camera = nearer;
    save(&mut renderer, &scene, "pixels-smooth", r);
    r.textures = Filter::Sharp;
    save(&mut renderer, &scene, "pixels-sharp", r);
    r.camera = Camera {
        target: Vec3::new(0.0, 0.1, 0.1),
        yaw: 20.0,
        pitch: 12.0,
        distance: 0.9,
        field_of_view: 32.0,
    };
    r.textures = Filter::Smooth;
    save(&mut renderer, &scene, "base", r);
    let mut r = Request::new(
        Camera::at_eye_level(&bounds, 35.0, 1.6, 3.0, 60.0),
        1280,
        800,
    );
    r.grid = true;
    save(&mut renderer, &scene, "eye-level", r);
    save(
        &mut renderer,
        &scene,
        "back",
        Request {
            camera: Camera::named(View::Back, &bounds, 1.0),
            ..base
        },
    );
    save(
        &mut renderer,
        &scene,
        "top",
        Request {
            camera: Camera::named(View::Top, &bounds, 1.0),
            ..base
        },
    );
    let prepared = prepare(&materials());
    let scene = renderer.upload(&prepared).unwrap();
    let mut r = three_quarters(prepared.bounds, 1200, 800);
    r.camera.yaw = 0.0;
    r.camera.pitch = 32.0;
    save(&mut renderer, &scene, "materials", r);
    r.camera = Camera {
        target: Vec3::new(-0.1, 0.1, 0.2),
        distance: 1.0,
        pitch: 12.0,
        yaw: 10.0,
        field_of_view: 32.0,
    };
    save(&mut renderer, &scene, "materials-low", r);
    let print = "echo BEGIN-PICTURES; tar -C \"$0\" -czf - . | base64 -w 1000; echo END-PICTURES";
    let printed = std::process::Command::new("sh")
        .args(["-c", print])
        .arg(&folder)
        .output()
        .unwrap();
    println!("{}", String::from_utf8(printed.stdout).unwrap());
    panic!("to look at");
}
