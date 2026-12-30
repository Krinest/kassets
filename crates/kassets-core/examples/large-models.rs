//! Writes the large models of the tests in a folder, for `tools/measure.sh`. Not a part of what is
//! published.
//!   large-models <folder>

use std::path::Path;
use std::{env, fs};

#[path = "../tests/large/mod.rs"]
mod large;

fn main() {
    let folder = env::args_os().nth(1).expect("a folder to write in");
    // Each has its own: a window opens on the first model of a folder.
    let place = |name: &str| {
        let place = Path::new(&folder).join(name);
        fs::create_dir_all(&place).unwrap();
        place
    };
    let sheet = large::sheet(large::FIVE_MILLION);
    large::write(&sheet, &place("five-million-triangles").join("sheet.glb"));
    let posts = large::posts(large::TEN_THOUSAND_PARTS);
    large::write(&posts, &place("ten-thousand-parts").join("posts.glb"));
    let models = place("five-thousand-models");
    large::fill(&models, large::FIVE_THOUSAND_MODELS);
    let stack = place("script-at-its-limits").join("stack.kasset");
    fs::write(stack, large::STACK).unwrap();
}
