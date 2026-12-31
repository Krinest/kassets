// The rays of the studio and their depth maps: what each point is lit by. Shared by the ground and
// the model. The numbers are those of `studio.rs`.

const AROUND: u32 = 128u;
// With the ones that are drawn while the main light moves.
const MOST_RAYS: u32 = 224u;

struct Ray {
    // And what it brings to a surface that faces it.
    right: vec4<f32>,
    // And how much of the light a surface has to stop to be in its map.
    up: vec4<f32>,
    to_light: vec4<f32>,
}

struct Lights {
    // The middle of the model, and half of the side of a depth map in metres: the ball that the maps of
    // the main light were drawn from.
    center: vec4<f32>,
    // The height of the ground, half of the side of its picture in metres, how far a point is moved
    // away from its surface before it looks for the main light.
    ground: f32,
    reach: f32,
    lift: f32,
    // How wide the steps between the rays of the main light are smoothed on the ground.
    steps: f32,
    // The cosine and the sine of the yaw of the main light.
    turn: vec4<f32>,
    // The axes of the main light: right, up and towards it.
    main: array<vec4<f32>, 3>,
    // The first of its rays, and the one after its last. Then one ray of how many is there: of those
    // of the main light, and of those that come from around.
    main_rays: vec4<u32>,
    rays: array<Ray, MOST_RAYS>,
    // The ball that each map of what comes from around was drawn from: they wait for the end of a
    // movement, which may change that of the model.
    around: array<vec4<f32>, AROUND>,
}

@group(0) @binding(0) var<uniform> lights: Lights;
@group(0) @binding(1) var depth_maps: texture_depth_2d_array;
@group(0) @binding(2) var depth_sampler: sampler_comparison;
@group(0) @binding(3) var studio: texture_cube<f32>;
@group(0) @binding(4) var smooth_sampler: sampler;

// A point from the middle of a ball, in sides of the maps that were drawn from it.
fn in_ball(point: vec3<f32>, ball: vec4<f32>) -> vec3<f32> {
    return (point - ball.xyz) / ball.w;
}

// How much of a ray gets to a point, given from the middle of the ball of its map in sides of it.
fn arrives(ray: u32, at: vec3<f32>) -> f32 {
    let across = dot(at, lights.rays[ray].right.xyz);
    let along = dot(at, lights.rays[ray].up.xyz);
    let depth = 0.5 - 0.5 * dot(at, lights.rays[ray].to_light.xyz);
    let uv = vec2(0.5 + 0.5 * across, 0.5 - 0.5 * along);
    // Past the last thing of the map nothing is behind anything: the ground goes on.
    return textureSampleCompareLevel(depth_maps, depth_sampler, uv, ray, min(depth, 1.0));
}

// Which ray stands for a step of them, the first step being 0. The same as `nth` in `studio.rs`.
fn nth(at: u32, every: u32) -> u32 {
    let turned = select(0u, at, every == 8u);
    return at * every + (every / 2u + turned) % every;
}

// The picture of the ground is finer near its middle.
const BEND: f32 = 0.35;

fn ground_uv(at: vec2<f32>) -> vec2<f32> {
    return bent_uv((at - lights.center.xz) / lights.reach);
}

fn bent_uv(flat: vec2<f32>) -> vec2<f32> {
    return 0.5 + 0.5 * flat * (1.0 + BEND) / (abs(flat) + BEND);
}

fn ground_place(uv: vec2<f32>) -> vec2<f32> {
    let bent = uv * 2.0 - 1.0;
    return bent * BEND / (1.0 + BEND - abs(bent));
}
