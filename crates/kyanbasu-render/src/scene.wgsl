struct Camera {
    size: vec2f,
    translation: vec2f,
    zoom: f32, // pixels per document point
    scale: f32,
    pad: vec2f,
}
struct Instance {
    rect: vec4f,
    radii: vec4f,
    kind: u32,
    ellipse: u32,
    first: u32,
    count: u32,
    opacity: f32,
    stroke: f32,
    outer: f32,
    sigma: f32,
}
struct Brush {
    axis: vec4f,
    first: u32,
    count: u32,
    color: u32,
    pad: u32,
}
struct Stop { offset: f32, color: u32 }

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> brushes: array<Brush>;
@group(0) @binding(3) var<storage, read> stops: array<Stop>;

@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlasSampler: sampler;

const GLYPH = 4u;
const SHADOW = 1u;
const OUTLINE = 2u;
const HANDLE = 3u;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(flat) halfSize: vec2f,
    @location(2) @interpolate(flat) index: u32,
}

@vertex fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Vertex {
    let i = instances[index];
    var origin = i.rect.xy * camera.zoom + camera.translation;
    var size = i.rect.zw * camera.zoom;
    // At native mask size, align texel centres with pixels. Horizontal
    // subpixel positioning is already baked into the sampled outline.
    if i.kind == GLYPH && abs(size.x - i.radii.z) < 0.001 {
        origin = round(origin);
    }
    if i.kind == OUTLINE {
        size = round(origin + size) - round(origin);
        origin = round(origin);
    }
    if i.kind == HANDLE {
        let radius = round(4.0 * camera.scale);
        origin = round(origin) - radius;
        size = vec2f(radius * 2.0);
    }
    let corners = array(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
    let margin = select(1.0 + (i.outer + 4.0*i.sigma) * camera.zoom, 0.0, i.kind == GLYPH);
    let local = corners[vertex] * (0.5 * size + margin);
    let pixel = origin + 0.5 * size + local;
    let clip = (pixel / camera.size * 2.0 - 1.0) * vec2f(1,-1);
    return Vertex(vec4f(clip,0,1), local, 0.5*size, index);
}

fn roundedBox(p: vec2f, h: vec2f, radii: vec4f) -> f32 {
    let pair = select(radii.xy, radii.wz, p.y > 0.0);
    let r = select(pair.x, pair.y, p.x > 0.0);
    let q = abs(p) - h + r;
    return length(max(q,vec2f(0))) + min(max(q.x,q.y),0.0) - r;
}

// Distance to the closest point in the first quadrant. Refine the
// parametric angle, including the axis endpoints for interior points.
fn ellipse(p: vec2f, h: vec2f) -> f32 {
    let q = abs(p);
    let z = q/h;
    if h.x == h.y { return length(q)-h.x; }
    var angle = atan2(max(z.y, 1e-7), max(z.x, 1e-7));
    var best = min(length(q-vec2f(h.x,0)),length(q-vec2f(0,h.y)));
    for(var k=0; k<5; k++) {
        let cs = vec2f(cos(angle), sin(angle));
        let point = h*cs;
        let tangent = h*vec2f(-cs.y, cs.x);
        let delta = point-q;
        best = min(best,length(delta));
        let curvature = dot(tangent,tangent)-dot(delta,point);
        angle = clamp(angle-dot(delta,tangent)/max(curvature,1e-8),0.0,1.57079633);
    }
    return select(-best,best,length(z)>1.0);
}

// Normal CDF via the Abramowitz-Stegun erf approximation.
fn cdf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.2316419 * abs(x));
    let poly = t*(0.319381530+t*(-0.356563782+t*(1.781477937+t*(-1.821255978+t*1.330274429))));
    return 0.5 + sign(x)*(0.5-0.39894228*exp(-0.5*x*x)*poly);
}

fn inset(y: f32, h: f32, r: f32) -> f32 {
    let d = max(abs(y)-h+r,0.0);
    return r - sqrt(max(0.0,r*r-d*d));
}

fn boxShadow(p: vec2f, h: vec2f, r: vec4f, sigma: f32) -> f32 {
    let lo = max(-h.y,p.y-4.0*sigma);
    let hi = min(h.y,p.y+4.0*sigma);
    if lo >= hi { return 0.0; }
    if all(r == vec4f(0)) {
        let x = cdf((h.x-p.x)/sigma)-cdf((-h.x-p.x)/sigma);
        return x*(cdf((h.y-p.y)/sigma)-cdf((-h.y-p.y)/sigma));
    }
    // Rounded corners vary the horizontal integration bounds. Integrate
    // horizontal strips analytically and sample only their corner insets.
    let stepY = (hi-lo)/12.0;
    var sum = 0.0;
    var prior = cdf((lo-p.y)/sigma);
    for(var k=0; k<12; k++) {
        let y = lo+(f32(k)+0.5)*stepY;
        let pair = select(r.xy, r.wz, y>0.0);
        let left = -h.x + inset(y,h.y,pair.x);
        let right = h.x - inset(y,h.y,pair.y);
        let next = cdf((y+0.5*stepY-p.y)/sigma);
        sum += (next-prior)*(cdf((right-p.x)/sigma)-cdf((left-p.x)/sigma));
        prior = next;
    }
    return sum;
}

fn premul(color: u32) -> vec4f {
    let c = unpack4x8unorm(color);
    return vec4f(c.rgb*c.a,c.a);
}

fn paint(index: u32, p: vec2f, size: vec2f) -> vec4f {
    let b = brushes[index];
    if b.count == 0u { return premul(b.color); }
    let axis = (b.axis.zw-b.axis.xy)*size;
    let t = dot(p-b.axis.xy*size,axis)/max(dot(axis,axis),1e-20);
    var prev = stops[b.first];
    for(var j=1u; j<b.count; j++) {
        let next = stops[b.first+j];
        if t < next.offset {
            let f = saturate((t-prev.offset)/max(next.offset-prev.offset,1e-20));
            return mix(premul(prev.color),premul(next.color),f);
        }
        prev = next;
    }
    return premul(prev.color);
}

@fragment fn fs(v: Vertex) -> @location(0) vec4f {
    let i = instances[v.index];
    let h = v.halfSize;
    let p = v.local;
    if i.kind == GLYPH {
        // Glyphs reuse radii for the atlas rectangle and first for RGBA.
        let texel = i.radii.xy + (p+h)/(2.0*h) * i.radii.zw;
        let mask = textureSampleLevel(atlas, atlasSampler, texel/vec2f(textureDimensions(atlas)), 0.0).r;
        return premul(i.first)*(mask*i.opacity);
    }
    let r = i.radii*camera.zoom;
    var d = roundedBox(p,h,r);
    if i.ellipse != 0u { d = ellipse(p,h); }
    let aa = max(fwidth(d),0.0001);
    let coverage = saturate(0.5-d/aa);
    if i.kind == OUTLINE || i.kind == HANDLE {
        let blue = vec4f(0.08,0.49,1.0,1.0);
        if d < -1.0 && i.kind == HANDLE { return vec4f(1); }
        return blue*select(0.0,1.0,d < 0.0 && d >= -1.0);
    }
    if i.kind == SHADOW {
        let sigma = i.sigma*camera.zoom;
        var mask = coverage;
        if sigma > 0.0 {
            if i.ellipse != 0u { mask = cdf(-d/sigma); }
            else { mask = boxShadow(p,h,r,sigma); }
        }
        return premul(brushes[i.first].color)*(mask*i.opacity);
    }
    var fill = vec4f(0);
    for(var j=0u; j<i.count; j++) {
        let c = paint(i.first+j,p+h,2.0*h);
        fill = c + fill*(1.0-c.a);
    }
    var color = fill*coverage;
    if i.stroke > 0.0 {
        let outer = saturate(0.5+(i.outer*camera.zoom-d)/aa);
        let inner = saturate(0.5+((i.outer-i.stroke)*camera.zoom-d)/aa);
        let stroke = paint(i.first+i.count,p+h,2.0*h);
        // Only the part inside the fill occludes it. This avoids a seam
        // where the two AA ramps meet for an outside stroke.
        color = stroke*(outer-inner) + fill*(coverage-stroke.a*(coverage-inner));
    }
    return color*i.opacity;
}
