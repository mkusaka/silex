// Port of Switchblade's two-pass fluid renderer. Animation uses logical
// points; only the field gradient and final dither use the texture grid.
struct Frame {
    viewport: vec2f,
    elapsed: f32,
    gravity: f32,
    drag: f32,
    duration: f32,
    scale: f32,
    specular: f32,
    background: vec3f,
    flags: u32,
    rest: vec3f,
    du: f32,
    peak: vec3f,
    dv: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var field_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;

const DROP = 0u;
const POOL = 1u;
const SHOULDER = 7.0;

struct Particle {
    @location(0) motion: vec4f,   // start.xy, velocity or extent.xy
    @location(1) profile: vec4f,  // radius, span, shape, amplitude
    @location(2) timing: vec3f,   // film, delay, lifetime
    @location(3) bits: u32,
}

struct Pose {
    head: vec2f,
    tail: vec2f,
    radii: vec2f, // head, tail
    weight: vec2f, // thickness, film
}

fn travel(bits: u32, s: f32) -> f32 {
    if (bits & 32u) == 0u {
        return s * s;
    }
    let beats = 6.2831853 * (2.0 + f32((bits >> 8u) & 1u));
    let remaining = 1.0 - (s - 0.5 * sin(beats * s) / beats);
    return 1.0 - remaining * remaining;
}

fn evaluate(p: Particle) -> Pose {
    var pose: Pose;
    let age = frame.elapsed - p.timing.y;
    let radius = p.profile.x;
    if age < 0.0 || age >= p.timing.z || radius <= 0.0 {
        return pose;
    }
    let life = max(p.timing.z, 0.001);
    let span = max(p.profile.y, 0.001);
    let kind = p.bits & 7u;
    let reduced = (frame.flags & 1u) != 0u;
    let start = p.motion.xy;
    let delta = p.motion.zw;
    pose.weight = vec2f(p.profile.w, p.timing.x);
    if !reduced && (p.bits & 8u) == 0u {
        let fade = min(0.9, 0.6 * life);
        let thinning = smoothstep(life - fade, life - 0.3 * fade, age);
        let drying = smoothstep(life - 0.5 * fade, life, age);
        pose.weight *= vec2f(1.0 - thinning, 1.0 - drying);
    }

    if kind == DROP {
        // Integrate drag analytically to keep the landing time independent
        // of the render cadence. Use ballistic motion near zero drag.
        var velocity = delta;
        if frame.drag > 0.001 {
            let decay = exp(-frame.drag * age);
            let distance_time = (1.0 - decay) / frame.drag;
            pose.head = start + delta * distance_time
                + vec2f(0.0, (frame.gravity / frame.drag) * (age - distance_time));
            velocity = delta * decay + vec2f(0.0, frame.gravity * distance_time);
        } else {
            pose.head = start + delta * age + vec2f(0.0, 0.5 * frame.gravity * age * age);
            velocity.y += frame.gravity * age;
        }
        let speed = length(velocity);
        let streak = min(speed * p.profile.y, 7.0 * radius);
        let direction = select(vec2f(0.0, 1.0), velocity / max(speed, 1.0), speed >= 1.0);
        pose.tail = pose.head - direction * streak;
        pose.radii = vec2f(radius, radius * (1.0 - 0.75 * saturate(streak / (4.0 * radius))));
    } else if kind == POOL {
        let s = min(age / span, 1.0) - 1.0;
        let pop = select(1.0 + 2.2 * s * s * s + 1.2 * s * s, 1.0, reduced);
        pose.radii = vec2f(radius * (0.3 + 0.7 * pop));
        let slip = select(p.profile.z * max(age - span, 0.0), 0.0, reduced);
        pose.head = start + vec2f(0.0, slip);
        pose.tail = pose.head;
    } else {
        let progress = travel(p.bits, select(saturate(age / span), 1.0, reduced));
        let drain = saturate((age / life - 0.45) / 0.55);
        let follow = select(0.0, progress * drain * drain, !reduced && (p.bits & 16u) != 0u);
        pose.head = start + delta * progress;
        pose.tail = start + delta * follow;
        pose.radii = vec2f(radius, radius * p.profile.z);
    }
    return pose;
}

struct Splat {
    @builtin(position) pos: vec4f,
    @location(0) q: vec2f,
    @location(1) @interpolate(flat) radii: vec2f,
    @location(2) @interpolate(flat) weight: vec2f,
    @location(3) @interpolate(flat) span: f32,
    @location(4) @interpolate(flat) stretch: f32,
    @location(5) @interpolate(flat) seed: f32,
    @location(6) @interpolate(flat) bits: u32,
}

@vertex
fn field_vs(@builtin(vertex_index) index: u32, p: Particle) -> Splat {
    var v: Splat;
    v.pos = vec4f(-2.0, -2.0, 0.0, 1.0);
    let pose = evaluate(p);
    if all(pose.weight <= vec2f(0.0)) || any(frame.viewport <= vec2f(0.0)) {
        return v;
    }
    v.radii = pose.radii;
    v.weight = pose.weight;
    v.seed = f32(p.bits >> 8u) / 16777215.0;
    v.bits = p.bits & 255u;
    let kind = p.bits & 7u;
    let pad = select(SHOULDER, 2.0 * SHOULDER, kind == DROP) + 1.5 / max(frame.scale, 0.5);
    var axis = vec2f(1.0, 0.0);
    var limits: vec2f;
    var width: f32;
    if kind == POOL {
        v.stretch = length(p.motion.zw);
        if v.stretch > 0.001 {
            axis = p.motion.zw / v.stretch;
        }
        let reach = pose.radii.x * 1.2 * (1.0 + v.stretch) + pad;
        limits = vec2f(-reach, reach);
        width = pose.radii.x * 1.2 + pad;
    } else {
        let segment = pose.head - pose.tail;
        v.span = length(segment);
        axis = select(vec2f(0.0, 1.0), segment / max(v.span, 0.001), v.span > 0.001);
        limits = vec2f(-pose.radii.y - pad, v.span + pose.radii.x + pad);
        width = max(pose.radii.x, pose.radii.y) + pose.radii.y + pad;
    }
    let right = index == 1u || index == 3u || index == 4u;
    let bottom = index == 2u || index >= 4u;
    v.q = vec2f(select(limits.x, limits.y, right), select(-width, width, bottom));
    let pt = pose.tail + axis * v.q.x + vec2f(-axis.y, axis.x) * v.q.y;
    v.pos = vec4f((pt / frame.viewport) * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
    return v;
}

// Distance to a capsule with an independent radius at each end.
fn capsule(q: vec2f, span: f32, r0: f32, r1: f32) -> f32 {
    let p = vec2f(abs(q.y), q.x);
    let h = max(span, 0.0001);
    let b = clamp((r0 - r1) / h, -0.999, 0.999);
    let a = sqrt(1.0 - b * b);
    let k = dot(p, vec2f(-b, a));
    if k < 0.0 { return length(p) - r0; }
    if k > a * h { return length(p - vec2f(0.0, h)) - r1; }
    return dot(p, vec2f(a, b)) - r0;
}

@fragment
fn field_fs(v: Splat) -> @location(0) vec4f {
    let kind = v.bits & 7u;
    let head = v.radii.x;
    let tail = v.radii.y;
    var sd: f32;
    var soft: f32;
    if kind == POOL {
        let d = vec2f(v.q.x / (1.0 + v.stretch), v.q.y);
        var angle = 0.0;
        if any(d != vec2f(0.0)) { angle = atan2(d.y, d.x); }
        let lobes = 1.0 + 0.15 * cos(3.0 * angle + v.seed * 37.0)
            + 0.09 * cos(5.0 * angle + v.seed * 91.0 + 1.7)
            + 0.05 * cos(8.0 * angle + v.seed * 173.0 + 4.1);
        sd = length(d) - 0.86 * head * lobes;
        soft = clamp(head * 0.55, 1.0, SHOULDER);
    } else if (v.bits & 32u) != 0u {
        let join = max(v.span - 2.6 * head, 0.0);
        let wave = 0.8 * tail * sin(v.q.x * 0.035 + v.seed * 40.0);
        let q = v.q + vec2f(0.0, wave * (1.0 - smoothstep(join, max(v.span, join + 0.0001), v.q.x)));
        let trail = capsule(q, v.span, tail * 0.7, tail);
        let bead = capsule(q - vec2f(join, 0.0), v.span - join, tail, head);
        sd = min(trail, bead);
        soft = clamp(select(tail, head, bead < trail), 1.0, SHOULDER);
    } else {
        let along = saturate(v.q.x / max(v.span, 0.001));
        sd = capsule(v.q, v.span, tail, head);
        soft = clamp(mix(tail, head, along), 1.0, select(SHOULDER, 2.0 * SHOULDER, kind == DROP));
    }
    let t = saturate(0.5 - 0.5 * sd / soft);
    let coverage = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
    return vec4f(v.weight * coverage, 0.0, 0.0);
}

struct Screen {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn screen_vs(@builtin(vertex_index) index: u32) -> Screen {
    let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return Screen(vec4f(corner * 2.0 - vec2f(1.0), 0.0, 1.0), vec2f(corner.x, 1.0 - corner.y));
}

// Bound the height of overlapping pools without flattening the silhouette.
fn level(h: f32) -> f32 {
    return select(1.0 - 0.5 * exp(0.5 - h), h, h <= 0.5);
}

fn sample_field(uv: vec2f) -> vec2f {
    return textureSampleLevel(field_tex, linear_clamp, uv, 0.0).rg;
}

fn gradient(uv: vec2f, step_uv: vec2f) -> f32 {
    return level(sample_field(uv + step_uv).r) - level(sample_field(uv - step_uv).r);
}

fn rounded_window(q: vec2f) -> f32 {
    let distance_to_box = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0);
    return 1.0 - smoothstep(-1.0, 1.0, distance_to_box - 10.0);
}

fn backdrop(uv: vec2f, dark: bool) -> vec3f {
    let bg = frame.background;
    let pt = uv * frame.viewport;
    let wall = select(bg * mix(0.70, 0.82, uv.y), bg * mix(2.6, 0.9, uv.y) + vec3f(0.004), dark);
    let a = abs(pt - frame.viewport * vec2f(0.36, 0.47)) - frame.viewport * vec2f(0.27, 0.33);
    let b = abs(pt - frame.viewport * vec2f(0.75, 0.58)) - frame.viewport * vec2f(0.19, 0.30);
    let face_a = select(bg * 1.02, bg * 5.5 + vec3f(0.012), dark);
    let face_b = select(bg * 0.93, bg * 9.0 + vec3f(0.03), dark);
    return mix(mix(wall, face_a, rounded_window(a)), face_b, rounded_window(b));
}

fn encode_srgb(linear: vec3f) -> vec3f {
    let high = 1.055 * pow(linear, vec3f(1.0 / 2.4)) - vec3f(0.055);
    return select(high, linear * 12.92, linear <= vec3f(0.0031308));
}

@fragment
fn composite_fs(screen: Screen) -> @location(0) vec4f {
    let proof = (frame.flags & 2u) != 0u;
    let dark = (frame.flags & 4u) != 0u;
    let uv = screen.uv;
    let field = sample_field(uv);
    let offset = sample_field(uv - vec2f(2.5, 4.0) / frame.viewport).r;
    // Derivatives must be evaluated before any nonuniform discard.
    let aa = clamp(0.75 * fwidth(field.r), 0.0005, 0.2);
    if !proof && max(max(field.r, field.g), offset) <= 0.003 {
        discard;
    }
    var body = smoothstep(0.5 - aa, 0.5 + aa, field.r);
    let heavy = smoothstep(0.6, 2.4, field.g);
    var stain = smoothstep(0.38, 0.60, field.g) * mix(0.36, 0.86, heavy);
    var shadow = 0.28 * smoothstep(0.22, 0.72, offset);

    let texel = vec2f(frame.du, frame.dv);
    let dx = gradient(uv, vec2f(frame.du, 0.0));
    let dy = gradient(uv, vec2f(0.0, frame.dv));
    let slope = vec2f(dx, dy) / (2.0 * max(texel * frame.viewport, vec2f(0.001)));
    let normal = normalize(vec3f(-12.0 * slope, 1.0));
    let light = normalize(vec3f(-0.42, -0.62, 0.66));
    let halfway = normalize(light + vec3f(0.0, 0.0, 1.0));

    let depth = saturate((level(field.r) - 0.5) * 2.0);
    let absorption = 1.0 - exp(-4.5 * depth);
    let rim = mix(frame.rest, frame.peak, 0.3) * vec3f(0.86, 0.80, 0.80);
    let deep = frame.rest * select(vec3f(0.40, 0.10, 0.13), vec3f(0.17, 0.035, 0.045), dark);
    var fluid = mix(rim, deep, absorption * 0.92);
    fluid *= 0.55 + 0.45 * max(dot(normal, light), 0.0);
    let alignment = max(dot(normal, halfway), 0.0);
    let gloss = (pow(alignment, 70.0) + 0.12 * pow(alignment, 28.0)) * frame.specular;
    fluid += vec3f(1.0, 0.93, 0.90) * gloss;
    let smear = frame.rest * mix(vec3f(0.52, 0.22, 0.24), vec3f(0.34, 0.07, 0.09), heavy);

    var envelope = 1.0;
    if (frame.flags & 1u) != 0u {
        envelope = smoothstep(0.0, 0.2, frame.elapsed)
            * (1.0 - smoothstep(frame.duration - 0.4, frame.duration, frame.elapsed));
    }
    shadow *= envelope * (1.0 - body);
    stain *= envelope;
    body *= envelope * 0.97;
    var rgb = fluid * body + smear * stain * (1.0 - body);
    var alpha = body + (stain + shadow * (1.0 - stain)) * (1.0 - body);
    if proof {
        rgb += backdrop(uv, dark) * (1.0 - alpha);
        alpha = 1.0;
    }

    let noise = fract(52.9829189 * fract(dot(screen.pos.xy, vec2f(0.06711056, 0.00583715))));
    rgb = saturate(rgb + ((noise - 0.5) / 255.0) * sqrt(max(rgb, vec3f(0.0005))) * 1.4);
    if (frame.flags & 8u) != 0u {
        // egui's unorm targets blend in encoded space. Convert the straight
        // color and premultiply again to avoid glowing transparent edges.
        rgb = encode_srgb(saturate(rgb / max(alpha, 0.000001))) * alpha;
    }
    return vec4f(rgb, alpha);
}
