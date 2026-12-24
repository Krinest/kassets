// From light to the pixels of the picture.

// Whether the target turns light into sRGB by itself.
override encodes: bool = true;

@group(0) @binding(0) var light: texture_multisampled_2d<f32>;
struct Tone {
    transparent: u32,
}
@group(0) @binding(1) var<uniform> tone: Tone;

@vertex
fn whole(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let at = vec2(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    return vec4(at, 0.0, 1.0);
}

// The curve "PBR Neutral" published by Khronos, with another number. A colour lit by a light of 1 comes out as it is in
// the material: a mid grey stays a mid grey, which a curve made for films does not do. Only what is
// brighter than 0.8 is pressed together, then goes to white. The 2 hundredths taken off are what a
// matte surface reflects of this studio besides its colour: Khronos takes 4, and dark colours
// would be darker than they are.
fn curve(light: vec3<f32>) -> vec3<f32> {
    let least = min(light.r, min(light.g, light.b));
    let offset = select(0.02, least - 12.5 * least * least, least < 0.04);
    let color = light - offset;
    let peak = max(color.r, max(color.g, color.b));
    let start = 0.78;
    if peak < start {
        return color;
    }
    let room = 1.0 - start;
    let pressed = 1.0 - room * room / (peak + room - start);
    let white = 1.0 - 1.0 / (0.15 * (peak - pressed) + 1.0);
    return mix(color * pressed / peak, vec3(pressed), white);
}

fn to_srgb(light: vec3<f32>) -> vec3<f32> {
    let bright = 1.055 * pow(max(light, vec3(0.0031308)), vec3(1.0 / 2.4)) - 0.055;
    return select(bright, light * 12.92, light <= vec3(0.0031308));
}

fn to_light(srgb: vec3<f32>) -> vec3<f32> {
    let bright = pow((max(srgb, vec3(0.04045)) + 0.055) / 1.055, vec3(2.4));
    return select(bright, srgb / 12.92, srgb <= vec3(0.04045));
}

// A pixel of the picture, in sRGB.
fn seen(at: vec2<f32>) -> vec4<f32> {
    let pixel = vec2<i32>(at);
    // The curve comes before the mean of the samples: a bright point would else eat its edge.
    var sum = vec4(0.0);
    for (var index = 0; index < 4; index++) {
        let sample = textureLoad(light, pixel, index);
        let there = clamp(sample.a, 0.0, 1.0);
        // The colour is that of the part that is there.
        sum += vec4(curve(max(sample.rgb, vec3(0.0)) / max(there, 1e-3)) * there, there);
    }
    let alpha = sum.a / 4.0;
    var color = to_srgb(clamp(sum.rgb / max(sum.a, 1e-3), vec3(0.0), vec3(1.0)));
    // Half a step of a pattern, or the soft shades of the ground would show steps.
    let pattern = fract(52.9829189 * fract(dot(floor(at), vec2(0.06711056, 0.00583715))));
    color = clamp(color + (pattern - 0.5) / 255.0, vec3(0.0), vec3(1.0));
    return vec4(color, select(alpha, 1.0, tone.transparent == 0u));
}

// What the target is given for a colour in sRGB.
fn encoded(color: vec4<f32>) -> vec4<f32> {
    return vec4(select(color.rgb, to_light(color.rgb), encodes), color.a);
}

@fragment
fn picture(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return encoded(seen(at.xy));
}
