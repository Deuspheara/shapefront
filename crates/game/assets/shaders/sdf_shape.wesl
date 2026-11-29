// Procedural signed-distance-field shapes. One material (and one draw call) per shape kind; every unit of
// that kind is a quad in a single dynamic mesh. Flat fill, thin lighter rim, 1 px anti-aliased edge.
// Vertex stage: Bevy's default 2D mesh vertex shader. Layout matches its VertexOutput (vertex colours on).

struct FragIn {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
}

// x = shape id. 0 circle, 1 square, 2 triangle, 3 dot-ring, 4 arrowhead, 5 hexagon, 6 pentagon, 7 diamond.
@group(2) @binding(0) var<uniform> params: vec4<f32>;

fn sd_circle(p: vec2<f32>, r: f32) -> f32 { return length(p) - r; }
fn sd_box(p: vec2<f32>, b: vec2<f32>) -> f32 {
    let d = abs(p) - b;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}
// Regular n-gon of circumradius r, pointing +x.
fn sd_ngon(p: vec2<f32>, r: f32, n: f32) -> f32 {
    let an = 3.14159265 / n;
    let a = atan2(p.y, p.x);
    let sector = floor(a / (2.0 * an) + 0.5) * 2.0 * an;
    let c = cos(sector);
    let s = sin(sector);
    let q = vec2<f32>(c * p.x + s * p.y, -s * p.x + c * p.y);
    return q.x - r * cos(an);
}
// Exact triangle distance (Inigo Quilez).
fn sd_tri(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, c: vec2<f32>) -> f32 {
    let e0 = b - a;
    let e1 = c - b;
    let e2 = a - c;
    let v0 = p - a;
    let v1 = p - b;
    let v2 = p - c;
    let pq0 = v0 - e0 * clamp(dot(v0, e0) / dot(e0, e0), 0.0, 1.0);
    let pq1 = v1 - e1 * clamp(dot(v1, e1) / dot(e1, e1), 0.0, 1.0);
    let pq2 = v2 - e2 * clamp(dot(v2, e2) / dot(e2, e2), 0.0, 1.0);
    let s = sign(e0.x * e2.y - e0.y * e2.x);
    let d0 = vec2<f32>(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x));
    let d1 = vec2<f32>(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x));
    let d2 = vec2<f32>(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x));
    let d = min(min(d0, d1), d2);
    return -sqrt(d.x) * sign(d.y);
}

fn shape_sd(id: i32, p: vec2<f32>) -> f32 {
    switch id {
        case 0: { return sd_circle(p, 0.9); }
        case 1: { return sd_box(p, vec2<f32>(0.78)) - 0.04; }
        case 2: { return sd_tri(p, vec2<f32>(0.95, 0.0), vec2<f32>(-0.6, 0.82), vec2<f32>(-0.6, -0.82)); }
        case 3: { return abs(sd_circle(p, 0.62)) - 0.2; }
        case 4: {
            // Arrowhead: a long triangle with a notch cut from the back.
            let outer = sd_tri(p, vec2<f32>(1.0, 0.0), vec2<f32>(-0.8, 0.7), vec2<f32>(-0.8, -0.7));
            let notch = sd_tri(p, vec2<f32>(-0.15, 0.0), vec2<f32>(-0.95, 0.45), vec2<f32>(-0.95, -0.45));
            return max(outer, -notch);
        }
        case 5: { return sd_ngon(p, 0.92, 6.0); }
        case 6: { return sd_ngon(p, 0.92, 5.0); }
        default: { return sd_box(vec2<f32>(p.x + p.y, p.x - p.y) * 0.7071, vec2<f32>(0.62)) ; }
    }
}

@fragment
fn fragment(in: FragIn) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - vec2<f32>(1.0);
    let id = i32(params.x + 0.5);
    let d = shape_sd(id, p);
    // Edge width: one screen pixel in uv units.
    let px = max(fwidth(d), 0.0001);
    let cover = 1.0 - smoothstep(-px, px, d);
    if cover <= 0.0 { discard; }
    // Thin lighter rim.
    let rim = smoothstep(-0.28, -0.12, d);
    let rgb = mix(in.color.rgb, vec3<f32>(1.0), rim * 0.32);
    return vec4<f32>(rgb, in.color.a * cover);
}
