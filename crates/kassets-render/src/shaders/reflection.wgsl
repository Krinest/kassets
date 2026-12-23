// The studio as rougher and rougher surfaces reflect it, one level after the other.

@group(0) @binding(0) var studio: texture_cube<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;

const LEVELS: u32 = 6u;
const SAMPLES: u32 = 256u;
const PI: f32 = 3.14159265;

struct Corner {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) side: u32,
    @location(2) @interpolate(flat) roughness: f32,
}

// The instance is the side of the cube, plus 6 for each level.
@vertex
fn whole(@builtin(vertex_index) index: u32, @builtin(instance_index) target_index: u32) -> Corner {
    let at = vec2(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    let roughness = f32(target_index / 6u) / f32(LEVELS - 1u);
    return Corner(vec4(at.x, -at.y, 0.0, 1.0), at, target_index % 6u, roughness);
}

fn toward(side: u32, at: vec2<f32>) -> vec3<f32> {
    switch side {
        case 0u: { return vec3(1.0, -at.y, -at.x); }
        case 1u: { return vec3(-1.0, -at.y, at.x); }
        case 2u: { return vec3(at.x, 1.0, at.y); }
        case 3u: { return vec3(at.x, -1.0, -at.y); }
        case 4u: { return vec3(at.x, -at.y, 1.0); }
        default: { return vec3(-at.x, -at.y, -1.0); }
    }
}

@fragment
fn reflection(in: Corner) -> @location(0) vec4<f32> {
    let normal = normalize(toward(in.side, in.at));
    if in.roughness == 0.0 {
        return textureSampleLevel(studio, smooth_sampler, normal, 0.0);
    }
    let up = select(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0), abs(normal.y) > 0.9);
    let right = normalize(cross(up, normal));
    let ahead = cross(normal, right);
    let alpha = in.roughness * in.roughness;
    let side = f32(textureDimensions(studio).x);
    let pixel = 4.0 * PI / (6.0 * side * side);
    var sum = vec4(0.0);
    var weight = 0.0;
    // Half vectors spread as the slopes of the surface are (GGX), the eye being straight above.
    for (var index = 0u; index < SAMPLES; index++) {
        let across = (f32(index) + 0.5) / f32(SAMPLES);
        let turn = 2.0 * PI * f32(reverseBits(index)) * 2.3283064365386963e-10;
        let cosine2 = (1.0 - across) / (1.0 + (alpha * alpha - 1.0) * across);
        let cosine = sqrt(cosine2);
        let sine = sqrt(max(1.0 - cosine2, 0.0));
        let half_way = right * (cos(turn) * sine) + ahead * (sin(turn) * sine) + normal * cosine;
        let light = 2.0 * cosine * half_way - normal;
        let facing = dot(normal, light);
        if facing <= 0.0 {
            continue;
        }
        // Each sample reads the level whose pixels are as wide as what it stands for.
        let spread = cosine2 * (alpha * alpha - 1.0) + 1.0;
        let density = alpha * alpha / (PI * spread * spread) / 4.0;
        let covered = 1.0 / (f32(SAMPLES) * density);
        let level = max(0.5 * log2(covered / pixel) + 1.0, 0.0);
        sum += textureSampleLevel(studio, smooth_sampler, light, level) * facing;
        weight += facing;
    }
    return sum / weight;
}
