// How much of the light gets to the ground around the model: from the sky, or from the main light.

struct Corner {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn whole(@builtin(vertex_index) index: u32) -> Corner {
    let uv = vec2(f32((index << 1u) & 2u), f32(index & 2u));
    return Corner(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment
fn ground(in: Corner) -> @location(0) vec4<f32> {
    let place = ground_place(in.uv);
    let flat = lights.center.xz + place * lights.reach;
    let point = vec3(flat.x, lights.ground + lights.lift, flat.y);
    let at = (point - lights.center.xyz) / lights.center.w;
    var lit = 0.0;
    var open = 0.0;
    for (var ray = lights.first; ray < lights.last; ray++) {
        let light = lights.rays[ray].to_light.y;
        if light <= 0.0 {
            continue;
        }
        open += light;
        lit += light * arrives(ray, at);
    }
    // Nothing is known past the edge: the light comes back before it.
    let seen = mix(lit / max(open, 1e-4), 1.0, smoothstep(0.55, 0.95, length(place)));
    return vec4(seen * lights.share);
}
