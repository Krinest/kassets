// The outline of the pieces that are chosen, and of what is under the pointer. After `tone.wgsl`.

// How much of a pixel is on what is chosen, seen or not, then where it is seen. Then the same for
// what is under the pointer.
@group(1) @binding(0) var marks: texture_2d<f32>;
struct Outline {
    // The pixels of the picture in one of the interface.
    scale: f32,
    // How much of each is there.
    chosen: f32,
    pointed: f32,
}
@group(1) @binding(1) var<uniform> outline: Outline;

// In pixels of the interface: the white line, thinner under the pointer, then the dark one around
// it. `parts.rs` knows their sum.
const LINE: f32 = 2.0;
const THIN: f32 = 1.0;
const EDGE: f32 = 1.0;
const DARK: f32 = 0.06;
const SHADE: f32 = 0.6;
// What is left of it where something hides the piece.
const FAINT: f32 = 0.4;

// A line around what is `near.x` pixels away, less than 0, and seen `near.y` pixels away. Its
// colour is multiplied by its opacity.
fn rim(near: vec2<f32>, line: f32, shown: f32) -> vec4<f32> {
    let edge = (line + EDGE) * outline.scale;
    let white = clamp(line * outline.scale + near.x, 0.0, 1.0);
    let whole = clamp(edge + near.x, 0.0, 1.0);
    let there = mix(FAINT, 1.0, clamp(edge + near.y, 0.0, 1.0)) * shown;
    let dark = (whole - white) * SHADE;
    return vec4(vec3(white + dark * DARK), white + dark) * there;
}

@fragment
fn outlined(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(at.xy);
    let size = vec2<i32>(textureDimensions(marks));
    let own = textureLoad(marks, pixel, 0);
    // How near the nearest of each is. A pixel it only covers in part is farther by the rest.
    var near = vec4(-1e3);
    if (own.x < 1.0 && outline.chosen > 0.0) || (own.z < 1.0 && outline.pointed > 0.0) {
        let reach = i32(ceil((LINE + EDGE) * outline.scale));
        for (var y = -reach; y <= reach; y++) {
            for (var x = -reach; x <= reach; x++) {
                let to = pixel + vec2(x, y);
                if any(to < vec2(0)) || any(to >= size) {
                    continue;
                }
                let there = textureLoad(marks, to, 0);
                let away = length(vec2(f32(x), f32(y)));
                near = max(near, select(vec4(-1e3), there - away, there > vec4(0.0)));
            }
        }
    }
    // Around it, never on it.
    let around_chosen = rim(near.xy, LINE, outline.chosen) * (1.0 - own.x);
    let around_pointed = rim(near.zw, THIN, outline.pointed) * (1.0 - own.z);
    let over = around_chosen + around_pointed * (1.0 - around_chosen.a);
    let under = seen(at.xy);
    let alpha = over.a + under.a * (1.0 - over.a);
    let color = over.rgb + under.rgb * under.a * (1.0 - over.a);
    return encoded(vec4(color / max(alpha, 1e-3), alpha));
}
