// The light of the ground around the model, against what it would be without the model.

struct Corner {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn whole(@builtin(vertex_index) index: u32) -> Corner {
    let uv = vec2(f32((index << 1u) & 2u), f32(index & 2u));
    return Corner(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

fn place(uv: vec2<f32>) -> vec2<f32> {
    return lights.center.xz + ground_place(uv) * lights.reach;
}

// First: how much of the light of the sky is hidden, and how far away it is, on the average, by
// what hides it. Then the same for the main light.
@fragment
fn hidden(in: Corner) -> @location(0) vec4<f32> {
    let flat = place(in.uv);
    let side = f32(textureDimensions(depth_maps).x);
    var sum = vec4(0.0);
    var open = 0.0;
    let every = max(lights.main_rays.z, 1u);
    let every_around = max(lights.main_rays.w, 1u);
    let around = AROUND / every_around;
    let count = around + (lights.main_rays.y - lights.main_rays.x) / every;
    for (var index = 0u; index < count; index++) {
        // Those of the main light are not always next to the others.
        let ray = select(
            lights.main_rays.x + nth(index - around, every),
            nth(index, every_around),
            index < around,
        );
        let to_light = lights.rays[ray].to_light.xyz;
        let light = lights.rays[ray].right.w * to_light.y;
        if light <= 0.0 {
            continue;
        }
        open += light;
        var ball = lights.center;
        if ray < AROUND {
            ball = lights.around[ray];
        }
        // How much wider its map is than those of the main light: 1 to the last bit when it is the same.
        let wider = 1.0 + (ball.w - lights.center.w) / lights.center.w;
        let at = in_ball(vec3(flat.x, lights.ground + lights.lift * wider, flat.y), ball);
        let across = vec2(dot(at, lights.rays[ray].right.xyz), -dot(at, lights.rays[ray].up.xyz));
        if max(abs(across.x), abs(across.y)) >= 1.0 {
            continue;
        }
        let depth = 0.5 - 0.5 * dot(at, to_light);
        let pixel = vec2<i32>((across * 0.5 + 0.5) * side);
        let nearest = textureLoad(depth_maps, pixel, ray, 0);
        let away = depth - nearest;
        // A map is 1 where it holds nothing, and the ground goes on past its end.
        if away > 0.0 && nearest < 1.0 {
            let found = vec2(light, light * away * 2.0 * wider);
            sum += select(vec4(vec2(0.0), found), vec4(found, vec2(0.0)), ray < AROUND);
        }
    }
    return sum / open;
}

@group(1) @binding(0) var hidden_map: texture_2d<f32>;

// Then the steps between the rays are smoothed: they are as wide as what hides the light is far,
// as the shadow is, and narrower than it.
fn smoothed(uv: vec2<f32>, sky: bool, spread: f32) -> f32 {
    const TAPS: u32 = 40u;
    let middle = place(uv);
    // Around as far as the shadow of the top of the model would need, for what is near its edge.
    // The point itself counts the most: a contact stays sharp.
    let own = textureSampleLevel(hidden_map, smooth_sampler, uv, 0.0);
    var found = select(own.zw, own.xy, sky) * 12.0;
    for (var tap = 0u; tap < 12u; tap++) {
        let to = middle + disc(tap, 12u) * spread * lights.center.w;
        let around = textureSampleLevel(hidden_map, smooth_sampler, ground_uv(to), 0.0);
        found += select(around.zw, around.xy, sky);
    }
    if found.x < 1e-5 {
        return 0.0;
    }
    let radius = found.y / found.x * spread * lights.center.w;
    var sum = 0.0;
    var weight = 0.0;
    for (var tap = 0u; tap < TAPS; tap++) {
        let away = disc(tap, TAPS);
        let around = textureSampleLevel(
            hidden_map, smooth_sampler, ground_uv(middle + away * radius), 0.0);
        let share = exp(-2.0 * dot(away, away));
        sum += share * select(around.z, around.x, sky);
        weight += share;
    }
    return sum / weight;
}

// Points spread evenly in a disc.
fn disc(index: u32, count: u32) -> vec2<f32> {
    let turn = f32(index) * 2.39996323;
    return vec2(cos(turn), sin(turn)) * sqrt((f32(index) + 0.5) / f32(count));
}

@fragment
fn ground(in: Corner) -> @location(0) vec4<f32> {
    let left = 1.0 - smoothed(in.uv, true, 0.4) - smoothed(in.uv, false, lights.steps);
    // Nothing is known past the edge: the light comes back before it.
    return vec4(mix(left, 1.0, smoothstep(0.55, 0.95, length(ground_place(in.uv)))));
}
