//! What a model costs when it shows all that a script may: the time and the memory of each step, from the
//! script to its picture and its files. It is alone in its file, so in its process: what another test
//! holds would be counted with it.
//!
//! It holds nothing to a bound, and lasts for minutes without a card. It is run when `MOST_SHOWN` of
//! `kassets-script` is to be chosen: `tools/try.sh test kassets-render what_the_most_that_is_shown_costs`.

use std::fs;
use std::time::Instant;

use kassets_core::changes::{Changes, Places, Said, Settings, Share, Target};
use kassets_core::export::as_seen;
use kassets_core::facts::Facts;
use kassets_core::limits::Measures;
use kassets_core::masks::Masks;
use kassets_core::model::Model;
use kassets_core::same::Same;
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, fbx, glb, read_model};
use kassets_render::{COLOR_FORMAT, Camera, Driver, Gpu, Light, Prepared, Renderer, Request, View};
use kassets_script::{Asked, Files, Stop};

/// The occurrences of the one mesh. Its boxes have twelve triangles each.
const POSTS: u64 = 10_000;

/// Of this process, in bytes: `VmRSS` for what it holds, `VmHWM` for the most that it held.
fn memory(what: &str) -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find_map(|line| line.strip_prefix(what));
    let kilobytes = line.unwrap().trim_start_matches(':').trim();
    let kilobytes = kilobytes.trim_end_matches(" kB");
    kilobytes.parse::<u64>().unwrap() << 10
}

fn step<T>(what: &str, work: impl FnOnce() -> T) -> T {
    // The most is counted again from here.
    fs::write("/proc/self/clear_refs", "5").unwrap();
    let (before, start) = (memory("VmRSS"), Instant::now());
    let done = work();
    let took = start.elapsed();
    let more = memory("VmHWM").saturating_sub(before);
    println!(
        "{what}: {took:.1?}, {} MB more at most, {} MB held after it",
        more / 1_000_000,
        memory("VmRSS") / 1_000_000
    );
    done
}

/// Another roughness on so many of the posts: each is then written with points of its own.
fn changed(model: &Model, count: u64) -> Changes {
    let mut changes = Changes::default();
    let posts = (0..model.parts.len()).filter(|part| model.parts[*part].mesh.is_some());
    for (at, part) in posts.take(count as usize).enumerate() {
        let roughness = Share::new(at as f32 / count as f32).unwrap();
        let settings = Settings {
            roughness: Some(Said::To(roughness)),
            ..Settings::default()
        };
        changes.put(Target::Object(model.part_path(part)), settings);
    }
    changes
}

#[test]
#[ignore = "it measures, for minutes, and is run when the most that is shown is to be chosen"]
fn what_the_most_that_is_shown_costs() {
    let script_limits = kassets_script::Limits::default();
    let (made, shown) = (script_limits.shapes.triangles, script_limits.shown);
    let boxes = shown / POSTS / 12;
    let script = format!(
        "local wood = ka.material('wood', {{ texture = {{ color = 'wood.png' }}, pattern = 0.2 }})
        local iron = ka.material('iron', {{ tint = '#3a3d40' }})
        return ka.model({{ version = 1, make = function()
            local boxes, posts = {{}}, {{}}
            for at = 1, {boxes} do
                local paint = if at % 2 == 0 then wood else iron
                boxes[at] = ka.box(0.1, 0.01, 0.1):move(0, at * 0.02, 0):paint(paint)
            end
            local post = ka.part('post', boxes)
            for at = 1, {POSTS} do
                posts[at] = post:move(at % 100 * 0.2, 0, at // 100 * 0.2):named('post_' .. at)
            end
            return ka.part('posts', posts)
        end }})"
    );
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let path = folder.root().join("posts.kasset");
    fs::write(&path, script).unwrap();
    let pixel = |x: u32, y: u32| image::Rgb([(x * 4) as u8, (y * 4) as u8, 40]);
    let picture = image::RgbImage::from_fn(64, 64, pixel);
    picture.save(folder.root().join("wood.png")).unwrap();
    let limits = Limits::default();

    let runnable = Runnable::named(&folder, &path).unwrap();
    let made_model = step("the script", || {
        let (asked, stop) = (Asked::default(), Stop::default());
        kassets_script::model(
            &runnable,
            &asked,
            &script_limits,
            &stop,
            &mut Files::default(),
        )
    });
    let made_model = made_model.unwrap_or_else(|error| panic!("{error}"));
    let model = &made_model.reading.model;
    println!(
        "{} triangles in {} parts",
        model.triangle_count(),
        model.parts.len()
    );

    let facts = step("the facts, with the checks", || {
        Facts::of_script(&path, &made_model.reading, &folder, &made_model.made_of).unwrap()
    });
    for finding in &facts.findings {
        println!("  {}", finding.what);
    }
    let prepared = step("ready for the card", || {
        Prepared::new(&folder, model, &limits)
    });
    step("its measures", || {
        Measures::of(model, &folder, prepared.on_card())
    });
    let same = step("the same parts", || Same::of_model(model));
    println!("  all were compared: {}", same.is_complete());
    let masks = step("the masks", || Masks::new(model, &|| true));
    println!("  {:?}", masks.err());

    for (what, count) in [
        ("as it is", 0),
        ("with as many changed as can be", made / (boxes * 12)),
    ] {
        println!("{what}:");
        let looks = Places::of(model).looks(&changed(model, count));
        let seen = step("  with its changes", || {
            as_seen(model, &looks, &folder, &limits).unwrap().model
        });
        for name in ["posts.glb", "posts.fbx"] {
            let to = folder.root().join(name);
            step(&format!("  {name} is written"), || {
                if name.ends_with(".fbx") {
                    fbx::write(&seen, &to, true).unwrap();
                } else {
                    let options = glb::Options {
                        replace: true,
                        ..glb::Options::default()
                    };
                    glb::write(&seen, &to, &options).unwrap();
                }
            });
            println!("  {} MB", fs::metadata(&to).unwrap().len() / 1_000_000);
            let read = step(&format!("  {name} is read again"), || {
                read_model(&folder, &to, &limits)
            });
            // The time of an FBX is bounded.
            if let Err(error) = read {
                println!("  it is not: {error}");
            }
        }
    }

    let gpu = Gpu::open(match std::env::var("KASSETS_TEST_DRIVER").as_deref() {
        Ok("card") => Driver::Card,
        _ => Driver::Software,
    });
    let gpu = gpu.expect("it needs lavapipe, or a card");
    println!("on {}:", gpu.adapter.name);
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let uploader = renderer.uploader();
    let held = step("  sent and lit under a hand", || {
        uploader.upload_held(&prepared, Light::default(), &|| true)
    });
    held.unwrap().unwrap().free();
    let scene = step("  sent and lit", || {
        uploader.upload(&prepared, Light::default(), &|| true)
    });
    let scene = scene.unwrap().unwrap();
    let camera = Camera::named(View::ThreeQuarters, &model.bounds().unwrap(), 1.0);
    let request = Request::new(camera, 512, 512);
    step("  a picture", || {
        renderer.picture(&scene, &request).unwrap()
    });
}
