// The model and the ground, in light that has no upper bound: `tone.wgsl` makes the picture.

struct Frame {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    // From the middle of the picture to its right and to its top, one metre away from the camera. The last
    // number of the right is how much of the cracks is left out, and that of the top how much of the
    // colours of the broken pieces is shown.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    sharp: u32,
    shadow: u32,
    grid: u32,
    transparent: u32,
    // The size of the picture.
    size: vec2<f32>,
    // How much of the light of the inside there is in place of the one of the studio.
    inside: f32,
    // How far the pieces of a broken model are from each other: see `broken.wgsl`.
    apart: f32,
    // The thing that is beside the model: the middle and half of the side of the picture of its
    // ground, and how much of it is there.
    beside: vec4<f32>,
}

@group(2) @binding(0) var<uniform> frame: Frame;
@group(2) @binding(1) var ground_map: texture_2d<f32>;
@group(2) @binding(2) var beside_map: texture_2d<f32>;

@group(0) @binding(6) var corner_colours: texture_2d<u32>;

const PI: f32 = 3.14159265;

fn ground_light(at: vec2<f32>) -> f32 {
    if frame.shadow == 0u {
        return 1.0;
    }
    return textureSampleLevel(ground_map, smooth_sampler, ground_uv(at), 0.0).r;
}

// What is left of the light of the ground by the thing that is beside.
fn beside_light(at: vec2<f32>) -> f32 {
    if frame.shadow == 0u || frame.beside.w == 0.0 {
        return 1.0;
    }
    let uv = bent_uv((at - frame.beside.xy) / frame.beside.z);
    return mix(1.0, textureSampleLevel(beside_map, smooth_sampler, uv, 0.0).r, frame.beside.w);
}

// ---- What is behind the model ----

struct Behind {
    @builtin(position) clip: vec4<f32>,
    @location(0) direction: vec3<f32>,
}

@vertex
fn behind(@builtin(vertex_index) index: u32) -> Behind {
    let at = vec2(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    let direction = frame.forward.xyz + frame.right.xyz * at.x + frame.up.xyz * at.y;
    // The depth of what is infinitely far.
    return Behind(vec4(at, 0.0, 1.0), direction);
}

// The light the tone curve turns into this grey.
fn light_of(grey: f32) -> f32 {
    return select(grey + 0.02, sqrt(grey * 0.08), grey < 0.02);
}

// How much of a line one pixel wide is on this pixel, for lines at every whole number.
fn line(at: vec2<f32>, width: vec2<f32>) -> f32 {
    let away = abs(fract(at - 0.5) - 0.5);
    let on = clamp(1.0 - away / width, vec2(0.0), vec2(1.0));
    // Lines closer than a few pixels would only be a veil.
    let apart = clamp(1.4 - width * 5.0, vec2(0.0), vec2(1.0));
    return max(on.x * apart.x, on.y * apart.y);
}

@fragment
fn background(in: Behind) -> @location(0) vec4<f32> {
    let direction = in.direction;
    let dx = frame.right.xyz * 2.0 / frame.size.x;
    let dy = frame.up.xyz * 2.0 / frame.size.y;
    // How much is left of the light of the ground.
    var left = 1.0;
    let height = frame.eye.y - lights.ground;
    if height > 0.0 && direction.y < 0.0 {
        let along = height / -direction.y;
        let at = frame.eye.xz + direction.xz * along;
        left = mix(ground_light(at) * beside_light(at), 1.0, frame.inside);
        if frame.grid != 0u {
            let step_x = (dx.xz - direction.xz * dx.y / direction.y) * along;
            let step_y = (dy.xz - direction.xz * dy.y / direction.y) * along;
            let width = max(abs(step_x) + abs(step_y), vec2(1e-6));
            let lines = max(line(at * 10.0, width * 10.0) * 0.16, line(at, width) * 0.34);
            let away = length(at - lights.center.xz) / max(lights.center.w * 5.0, 2.0);
            left *= 1.0 - lines * (1.0 - smoothstep(0.35, 1.0, away));
        }
    }
    if frame.transparent != 0u {
        return vec4(0.0, 0.0, 0.0, 1.0 - left);
    }
    // A little lighter where the ground is, without a line at the horizon.
    let slope = normalize(direction).y;
    let grey = mix(0.54, 0.44, smoothstep(-0.55, 0.35, slope));
    return vec4(vec3(light_of(grey * left)), 1.0);
}

// ---- The model ----

struct Point {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uvs: vec4<f32>,
    @location(4) @interpolate(flat) side: f32,
    @location(5) @interpolate(flat) piece: u32,
    // Where it is along the axes of the part, in metres, and the first two of these axes. Only for a
    // texture that is laid along them.
    @location(6) along: vec3<f32>,
    @location(7) @interpolate(flat) axis_x: vec3<f32>,
    @location(8) @interpolate(flat) axis_y: vec3<f32>,
    // `scale` and `projected` of the change of the piece. They come from here: the pixels beside a
    // triangle, which tell the size of what is read, find nothing in a buffer with lavapipe.
    @location(9) @interpolate(flat) laid: vec2<f32>,
    // See `lacking`.
    @location(10) lacks: vec4<f32>,
}

// The axes of a part, turned so that a picture is upright on it whatever tool made the model: the one
// nearest to the height is the second, and the one nearest to the width of the others the first.
fn axes_of(place: Place) -> array<vec3<f32>, 2> {
    var axes = array(
        unit(vec3(place.x.x, place.y.x, place.z.x), vec3(0.0)),
        unit(vec3(place.x.y, place.y.y, place.z.y), vec3(0.0)),
        unit(vec3(place.x.z, place.y.z, place.z.z), vec3(0.0)),
    );
    var high = 1u;
    if abs(axes[0].y) > abs(axes[high].y) {
        high = 0u;
    }
    if abs(axes[2].y) > abs(axes[high].y) {
        high = 2u;
    }
    var wide = (high + 1u) % 3u;
    let other = (high + 2u) % 3u;
    if abs(axes[other].x) > abs(axes[wide].x) {
        wide = other;
    }
    let up = unit(axes[high] * select(-1.0, 1.0, axes[high].y >= 0.0), vec3(0.0, 1.0, 0.0));
    let across = axes[wide] * select(-1.0, 1.0, axes[wide].x >= 0.0);
    // A flat part, or one that leans, has no such three axes.
    let upright = unit(cross(up, vec3(0.0, 0.0, 1.0)), vec3(1.0, 0.0, 0.0));
    return array(unit(across - up * dot(across, up), upright), up);
}

@vertex
fn model(in: Vertex, place: Place, @builtin(instance_index) piece: u32) -> Point {
    return point_of(in, place, piece, false);
}

// `is_along` asks for its axes whatever is worn.
fn point_of(in: Vertex, place: Place, piece: u32, is_along: bool) -> Point {
    let point = vec4(in.position, 1.0);
    let world = vec3(dot(place.x, point), dot(place.y, point), dot(place.z, point));
    let normal = vec3(
        dot(place.normal_x.xyz, in.normal),
        dot(place.normal_y.xyz, in.normal),
        dot(place.normal_z.xyz, in.normal),
    );
    let tangent = vec3(
        dot(place.x.xyz, in.tangent.xyz),
        dot(place.y.xyz, in.tangent.xyz),
        dot(place.z.xyz, in.tangent.xyz),
    );
    let side = place.normal_x.w;
    var along = vec3(0.0);
    var axes = array(vec3(0.0), vec3(0.0));
    let change = changes[piece];
    if change.projected > 0.0 || is_along {
        axes = axes_of(place);
        let from_part = world - vec3(place.x.w, place.y.w, place.z.w);
        along = vec3(
            dot(from_part, axes[0]),
            dot(from_part, axes[1]),
            dot(from_part, cross(axes[0], axes[1])),
        );
    }
    return Point(
        frame.view_projection * vec4(world, 1.0),
        world,
        unit(normal, vec3(0.0, 1.0, 0.0)),
        vec4(unit(tangent, vec3(0.0)), in.tangent.w * side),
        in.uvs,
        side,
        piece,
        along,
        axes[0],
        axes[1],
        vec2(change.scale, change.projected),
        lacking(corner_colours, piece, in.index),
    );
}

fn unit(v: vec3<f32>, otherwise: vec3<f32>) -> vec3<f32> {
    let long = length(v);
    if long > 1e-20 {
        return v / long;
    }
    return otherwise;
}

// A point of a surface and all that its light depends on.
struct Surface {
    position: vec3<f32>,
    // The side of the triangle that is seen, whatever its corners say.
    plane: vec3<f32>,
    // Of the corners, then with the bumps of the normal map.
    flat_normal: vec3<f32>,
    normal: vec3<f32>,
    to_eye: vec3<f32>,
    // What a colour sends back in every direction, and what is reflected.
    diffuse: vec3<f32>,
    reflected: vec3<f32>,
    // The square of the roughness.
    alpha: f32,
    occlusion: f32,
    emissive: vec3<f32>,
    // How much of the surface is there, and what goes through it.
    opacity: f32,
    through: vec3<f32>,
}

// The normals of leaves are bent on purpose. These are cosines of the angle between a triangle and
// the normal of its corners: up to 18 degrees it is that of a shape, from 45 it is a bent one, and
// from 72 it nearly lies on the triangle.
const FOLLOWS: f32 = 0.95;
const BENT: f32 = 0.7;
const LIES: f32 = 0.3;

// Another axis than the one a surface faces is seen from this share of it on: 37 degrees from it.
const NEARLY: f32 = 0.75;

// The texture that is worn, seen from one side of the part: its right and its top along the axes of
// the part, and those axes in the space of the model.
fn from_side(
    along: Along,
    right: vec3<f32>,
    up: vec3<f32>,
    axes: mat3x3<f32>,
    corners: vec3<f32>,
    pattern: f32,
) -> Side {
    let to_right = axes * right;
    let to_up = axes * up;
    return Side(
        vec2(dot(along.at, right), -dot(along.at, up)) / pattern,
        vec2(dot(along.dx, right), -dot(along.dx, up)) / pattern,
        vec2(dot(along.dy, right), -dot(along.dy, up)) / pattern,
        // Only what lies on the surface leans it.
        to_right - corners * dot(to_right, corners),
        to_up - corners * dot(to_up, corners),
    );
}

// Where a point is along the axes of its part, and how that changes from a pixel to the next.
struct Along {
    at: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
}

// How the places of a surface change from a pixel to the next.
struct Slopes {
    across: vec3<f32>,
    down: vec3<f32>,
    along: Along,
}

fn slopes_of(in: Point) -> Slopes {
    return Slopes(
        dpdx(in.position),
        dpdy(in.position),
        Along(in.along, dpdx(in.along), dpdy(in.along)),
    );
}

// How a texture is laid. `out` is the side of the triangle that is its front, `map` is the one whose
// coordinates it has, and `laid` is as the one of `Point`. The two ways are both made, and one is
// chosen: see `first_side`.
fn lay(
    in: Point,
    uvs: Uvs,
    slopes: Slopes,
    corners: vec3<f32>,
    out: vec3<f32>,
    map: u32,
    laid: vec2<f32>,
) -> Laid {
    let across = slopes.across;
    let down = slopes.down;
    let along = slopes.along;
    let scale = laid.x;
    let is_projected = laid.y > 0.0;
    let pattern = select(1.0, laid.y, is_projected);

    // With the coordinates of the model. Where they grow on the surface (Mikkelsen, 2010): the model
    // has tangents only when it has a normal map, and they are those of its own.
    let dx = turned(map, uvs.dx) * scale;
    let dy = turned(map, uvs.dy) * scale;
    let first = cross(down, corners);
    let second = cross(corners, across);
    let turn = select(-1.0, 1.0, dot(across, first) >= 0.0);
    let right = unit((first * dx.x + second * dy.x) * turn, vec3(0.0));
    // V goes down.
    let up = unit((first * dx.y + second * dy.y) * -turn, vec3(0.0));

    // Without them. The normals of leaves are bent: they do not say what a surface faces.
    let facing = select(out, corners, dot(out, corners) >= BENT);
    let axes = mat3x3(in.axis_x, in.axis_y, cross(in.axis_x, in.axis_y));
    let faces = facing * axes;
    let much = abs(faces);
    let most = max(much.x, max(much.y, much.z));
    let share = max(much - most * NEARLY, vec3(0.0));
    let whole = max(share.x + share.y + share.z, 1e-20);
    // The right and the top of the picture for who looks at each side of a box.
    let side = select(vec3(-1.0), vec3(1.0), faces >= vec3(0.0));
    let height = vec3(0.0, 1.0, 0.0);
    let x = from_side(along, vec3(0.0, 0.0, -side.x), height, axes, corners, pattern);
    return Laid(
        Side(
            select((turned(map, uvs.at) + look.maps[map].shift) * scale, x.at, is_projected),
            select(dx, x.dx, is_projected),
            select(dy, x.dy, is_projected),
            select(right, x.right, is_projected),
            select(up, x.up, is_projected),
        ),
        from_side(along, vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, -side.y), axes, corners, pattern),
        from_side(along, vec3(side.z, 0.0, 0.0), height, axes, corners, pattern),
        select(vec3(1.0, 0.0, 0.0), share / whole, is_projected),
    );
}

// How a surface is seen, before what it is made of.
struct Seen {
    uvs: Uvs,
    slopes: Slopes,
    to_eye: vec3<f32>,
    // The normal of the corners, and the side of the triangle that is seen.
    corners: vec3<f32>,
    plane: vec3<f32>,
    // The side of the triangle that is its front.
    out: vec3<f32>,
    // -1 where the normal of the corners looks away.
    turned: f32,
}

fn seen_at(in: Point, front: bool) -> Seen {
    let uvs = coordinates(in.uvs, frame.sharp != 0u);
    let slopes = slopes_of(in);
    let to_eye = normalize(frame.eye.xyz - in.position);
    let corners = unit(in.normal, vec3(0.0, 1.0, 0.0));
    var plane = unit(cross(slopes.across, slopes.down), corners);
    plane *= select(-1.0, 1.0, dot(plane, to_eye) >= 0.0);

    // The plane looks at the eye, and the front of a mirrored part is turned over.
    let side = select(-1.0, 1.0, front == (in.side > 0.0));
    // A mirrored part has its triangles turned over.
    var turned = side;
    // A bent normal says where a leaf gets its light from, on both of its sides. One that is less
    // bent is left as it is when it looks at the eye, but not when it follows the triangle: near
    // the edges of a cloth it looks at the eye by a little, and a seam would be seen there.
    let along = dot(corners, plane);
    if along > -BENT || (along > -FOLLOWS && dot(corners, to_eye) > 0.0) {
        turned = 1.0;
    }
    return Seen(uvs, slopes, to_eye, corners, plane, plane * side, turned);
}

// What a point of a surface is made of, with its bumps.
struct Skin {
    color: vec3<f32>,
    roughness: f32,
    metallic: f32,
    // See `Matter`.
    own_metallic: f32,
    occlusion: f32,
    // The normal with the bumps, of any length.
    bent: vec3<f32>,
    // What makes it look rougher.
    small: Small,
}

// Bumps too small to be seen make a surface look rougher, and so do edges thinner than a pixel.
struct Small {
    hidden: f32,
    edge: f32,
}

// `long` is the length of the normal that is read, and `scale` how much its bumps count.
fn small(long: f32, scale: f32, bent: vec3<f32>) -> Small {
    let mean = clamp(long, 0.05, 1.0);
    let hidden = max((1.0 - mean) / mean - 0.012, 0.0) * scale * scale;
    let dx = dpdx(bent);
    let dy = dpdy(bent);
    let edge = min(0.5 * (dot(dx, dx) + dot(dy, dy)), 0.18);
    return Small(hidden, edge);
}

// The one of the piece, under its layers.
fn own_skin(in: Point, seen: Seen) -> Skin {
    let map = max(look.worn, 1u) - 1u;
    let laid = lay(in, seen.uvs, seen.slopes, seen.corners, seen.out, map, in.laid);
    let made = matter(in.piece, seen.uvs, laid, in.lacks);
    let bump = made.bump;
    // As MikkTSpace asks: the axes are used as they come between the corners.
    let bitangent = cross(in.normal, in.tangent.xyz) * in.tangent.w;
    let scale = look.normal_scale;
    var bent = in.tangent.xyz * bump.x * scale + bitangent * bump.y * scale + in.normal * bump.z;
    if look.maps[4].is_worn != 0u {
        bent = made.slope + seen.corners * bump.z;
    }
    return Skin(
        made.color,
        made.roughness,
        made.metallic,
        made.own_metallic,
        mix(1.0, made.occlusion, look.occlusion),
        bent,
        small(length(bump), scale, bent),
    );
}

fn surface(in: Point, front: bool) -> Surface {
    let seen = seen_at(in, front);
    return surface_of(in, seen, own_skin(in, seen));
}

fn surface_of(in: Point, seen: Seen, skin: Skin) -> Surface {
    let uvs = seen.uvs;
    let to_eye = seen.to_eye;
    let base = skin.color;
    let metallic = skin.metallic;
    let flat_normal = seen.corners * seen.turned;
    var normal = unit(skin.bent, in.normal) * seen.turned;

    // Seen almost from its side, a bump may face away: it is brought back to the limit.
    let away = dot(normal, to_eye);
    if away < 0.02 {
        normal = normalize(normal + to_eye * (0.02 - away));
    }

    var alpha = clamp(skin.roughness, 0.045, 1.0);
    alpha *= alpha;
    alpha = sqrt(clamp(alpha * alpha + 2.0 * skin.small.hidden + skin.small.edge, 0.0, 1.0));

    // How much is reflected from every side, in the approximation of Karis (2014).
    let facing = clamp(dot(normal, to_eye), 0.0, 1.0);
    let r = sqrt(alpha) * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y;
    let share = vec2(-1.04, 1.04) * a + r.zw;
    let color = mix(vec3(0.04), base, metallic);
    let once = color * share.x + share.y;
    // Light that bounces several times between the bumps is not lost (Fdez-Agüera, 2019).
    let reflected = once * (1.0 + color * (1.0 / max(share.x + share.y, 0.1) - 1.0));

    let transmission = look.emissive.w * (1.0 - skin.own_metallic);
    let kept = (1.0 - reflected) * (1.0 - metallic);
    let let_through = (1.0 - reflected) * (1.0 - skin.own_metallic);
    var there = opacity(uvs, in.lacks);
    if look.cutoff >= 0.0 {
        // Over the width of a pixel, so that the edge has no stairs.
        there = clamp((there - look.cutoff) / max(fwidth(there), 1e-4) + 0.5, 0.0, 1.0);
    }
    return Surface(
        in.position,
        seen.plane,
        flat_normal,
        normal,
        to_eye,
        base * kept * (1.0 - transmission),
        reflected,
        alpha,
        skin.occlusion,
        look.emissive.rgb * texel(6u, emissive_map, emissive_sampler, uvs).rgb,
        there,
        base * let_through * transmission,
    );
}

// How a surface is lifted to look for its light, in sides of a map: as many pixels, whatever the ball of
// the map.
struct Start {
    // How far it is lifted along the normal of the corners, and along that of the triangle.
    up: vec3<f32>,
    across: vec3<f32>,
    // How much the normal is bent, from 0 to 1, and whether it is too much to leave the triangle.
    bent: f32,
    lies: bool,
}

fn start(s: Surface) -> Start {
    let lift = lights.lift / lights.center.w;
    let along = dot(s.flat_normal, s.plane);
    return Start(
        s.flat_normal * lift,
        s.plane * lift,
        1.0 - smoothstep(BENT, FOLLOWS, along),
        along < LIES,
    );
}

// How much of a ray gets to a surface that is there in the ball of its map.
fn reaches(ray: u32, middle: vec3<f32>, at: Start) -> f32 {
    let arrived = arrives(ray, middle + at.up);
    if at.bent <= 0.0 || arrived >= 1.0 {
        return arrived;
    }
    // A bent normal takes light from behind the triangle, which then hides it from itself: it is
    // looked for again from the side it comes from. What is behind a closed object is inside of it,
    // and stays in the dark.
    let behind = dot(at.across, lights.rays[ray].to_light.xyz) < 0.0;
    if !behind && !at.lies {
        return arrived;
    }
    let beside = middle + select(at.across, -at.across, behind);
    return max(arrived, at.bent * arrives(ray, beside));
}

fn studio_light(s: Surface) -> vec3<f32> {
    let at = start(s);
    let mirror = reflect(-s.to_eye, s.normal);
    // The rays are too far apart to follow the reflection of a mirror: they say how much of what is
    // around it is hidden.
    let narrow = mix(24.0, 4.0, s.alpha);

    var sky = 0.0;
    var below = 0.0;
    var open = 0.0;
    var seen = 0.0;
    var looked = 1e-4;
    let every_around = max(lights.main_rays.w, 1u);
    for (var index = 0u; index < AROUND / every_around; index++) {
        let ray = nth(index, every_around);
        let to_light = lights.rays[ray].to_light.xyz;
        let facing = dot(s.normal, to_light);
        if facing <= 0.0 {
            continue;
        }
        let arrived = reaches(ray, in_ball(s.position, lights.around[ray]), at);
        let light = lights.rays[ray].right.w * facing;
        open += light;
        if ray < AROUND / 2u {
            sky += light * arrived;
        } else {
            below += light * arrived;
        }
        let near = exp2(narrow * (dot(mirror, to_light) - 1.0));
        looked += near;
        seen += near * arrived;
    }
    let middle = in_ball(s.position, lights.center);
    var main = 0.0;
    var main_seen = 0.0;
    let every = max(lights.main_rays.z, 1u);
    let steps = (lights.main_rays.y - lights.main_rays.x) / every;
    for (var index = 0u; index < steps; index++) {
        let ray = lights.main_rays.x + nth(index, every);
        let facing = dot(s.normal, lights.rays[ray].to_light.xyz);
        if facing <= 0.0 {
            continue;
        }
        let arrived = reaches(ray, middle, at);
        main += lights.rays[ray].right.w * facing * arrived;
        main_seen += arrived;
    }
    main_seen /= f32(steps);

    // The ground sends back less where it is in the shadow of the model.
    let height = max(s.position.y - lights.ground, 0.0);
    let under = s.position.xz + s.normal.xz * height * 0.5;
    let wide = height * 0.9 + lights.lift;
    let ground = (ground_light(under) * 2.0
        + ground_light(under + vec2(wide, 0.0)) + ground_light(under - vec2(wide, 0.0))
        + ground_light(under + vec2(0.0, wide)) + ground_light(under - vec2(0.0, wide))) / 6.0;
    let around = sky + below * ground;

    // What hides the sky is lit too, and has about the same colour (Jimenez and others, 2016).
    let hidden = clamp(around / max(open, 1e-4), 0.0, 1.0) * s.occlusion;
    let color = clamp(s.diffuse, vec3(0.0), vec3(1.0));
    let bounced = max(
        vec3(hidden),
        ((hidden * (2.0404 * color - 0.3324) + (-4.7951 * color + 0.6417)) * hidden
            + (2.7552 * color + 0.6903)) * hidden,
    );
    let diffuse = s.diffuse * (bounced * open + main);

    // The studio in the reflection: what is around, then the main light.
    let level = sqrt(s.alpha) * f32(textureNumLevels(studio) - 1u);
    let turn = lights.turn.xy;
    let turned = vec3(
        mirror.x * turn.x - mirror.z * turn.y,
        mirror.y,
        mirror.x * turn.y + mirror.z * turn.x,
    );
    var reflection = textureSampleLevel(studio, smooth_sampler, turned, level).r;
    if mirror.y < 0.0 {
        let hit = s.position.xz + mirror.xz * height / max(-mirror.y, 0.02);
        reflection *= mix(1.0, ground_light(hit), smoothstep(0.0, 0.25, -mirror.y));
    }
    // What hides the studio is not black: it is lit as well as the place it is seen from.
    reflection = mix(0.25 * hidden, reflection, seen / looked) * mix(1.0, s.occlusion, 0.7);
    let to_main = vec3(
        dot(mirror, lights.main[0].xyz),
        dot(mirror, lights.main[1].xyz),
        dot(mirror, lights.main[2].xyz),
    );
    reflection += textureSampleLevel(studio, smooth_sampler, to_main, level).g * main_seen;
    return diffuse + s.reflected * reflection;
}

// What a room gets under its roof, where the depth maps, which only know what light from outside meets
// first, say that all is hidden. Nothing is looked for in them: it comes from every side, the most from
// above, and a wall does not get as much as the next one, so that they are told apart. It is a little
// weaker low down: the floor is then not as light as the table that hides a part of it.
fn inside_light(s: Surface) -> vec3<f32> {
    let n = s.normal;
    let facing = 0.76 + dot(n, vec3(0.045, 0.22, 0.045)) + 0.07 * (n.x * n.x - n.z * n.z);
    let height = 2.0 * max(lights.center.y - lights.ground, 1e-6);
    let high = clamp((s.position.y - lights.ground) / height, 0.0, 1.0);
    let light = facing * mix(0.75, 1.0, high) * s.occlusion;

    // The studio without its main light. It does not turn with the direction that light had.
    let level = sqrt(s.alpha) * f32(textureNumLevels(studio) - 1u);
    let mirror = reflect(-s.to_eye, n);
    let around = textureSampleLevel(studio, smooth_sampler, mirror, level).r;
    return s.diffuse * light + s.reflected * around * mix(1.0, s.occlusion, 0.7);
}

fn lit(s: Surface) -> vec3<f32> {
    if frame.inside >= 1.0 {
        return inside_light(s);
    }
    let usual = studio_light(s);
    if frame.inside <= 0.0 {
        return usual;
    }
    return mix(usual, inside_light(s), frame.inside);
}

@fragment
fn solid(in: Point, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return solid_light(surface(in, front));
}

fn solid_light(s: Surface) -> vec4<f32> {
    return vec4(lit(s) + s.emissive, 1.0);
}

// For the depth alone, in a pass that also has colours.
@fragment
fn nothing() -> @location(0) vec4<f32> {
    return vec4(0.0);
}

struct Covered {
    @location(0) light: vec4<f32>,
    @builtin(sample_mask) samples: u32,
}

@fragment
fn cutout(in: Point, @builtin(front_facing) front: bool) -> Covered {
    return cutout_light(surface(in, front));
}

fn cutout_light(s: Surface) -> Covered {
    let count = u32(round(s.opacity * 4.0));
    if count == 0u {
        discard;
    }
    return Covered(vec4(lit(s) + s.emissive, 1.0), (1u << count) - 1u);
}

// What is behind a surface one can see through is first dimmed and tinted by it...
@fragment
fn dimmed(in: Point, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return dimming(surface(in, front));
}

fn dimming(s: Surface) -> vec4<f32> {
    let through = 1.0 - s.opacity + s.opacity * s.through;
    return vec4(through, 1.0 - dot(through, vec3(1.0 / 3.0)));
}

// ...then its own light is added.
@fragment
fn added(in: Point, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return added_light(surface(in, front));
}

fn added_light(s: Surface) -> vec4<f32> {
    return vec4((lit(s) + s.emissive) * s.opacity, 0.0);
}
