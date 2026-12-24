struct Camera {
    size: vec2f,
    translation: vec2f,
    zoom: f32, // pixels per document point
    scale: f32,
    pad: vec2f,
}
struct Instance {
    rect: vec4f,
    xform: vec4f,
    xform_tail: vec4f,
    radii: vec4f,
    kind: u32,
    ellipse: u32,
    first: u32,
    count: u32,
    opacity: f32,
    stroke: f32,
    outer: f32,
    sigma: f32,
    clip: u32,
    // Scalar padding: a vec3u member would align to 16 and make the stride 128, not Rust's 112.
    pad0: u32,
    pad1: u32,
    pad2: u32,
}
struct Clip { inv0: vec4f, inv1: vec4f, size: vec2f, size_pad: vec2f, radii: vec4f, parent: u32, pad0: u32, pad1: u32, pad2: u32 }
struct Brush {
    axis: vec4f,
    image: vec4f,
    first: u32,
    count: u32,
    color: u32,
    mode: u32, // solid/linear, radial, fill, fit, crop, tile
}
struct Stop { offset: f32, color: u32 }

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> brushes: array<Brush>;
@group(0) @binding(3) var<storage, read> stops: array<Stop>;
@group(0) @binding(4) var<storage, read> clips: array<Clip>;

@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlasSampler: sampler;

const INNER_SHADOW = 8u;
@group(1) @binding(2) var colorAtlas: texture_2d<f32>;
const COLOR_GLYPH = 9u;
const GLYPH = 4u;
const SHADOW = 1u;
const OUTLINE = 2u;
const HANDLE = 3u;
const MARQUEE = 5u;
const STEM = 6u;
const TEXT_MARK = 7u;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(flat) halfSize: vec2f,
    @location(2) @interpolate(flat) index: u32,
    @location(3) world: vec2f,
}

@vertex fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Vertex {
    let i = instances[index];
    let localSize = i.rect.zw;
    let half = 0.5 * localSize;
    let affine = mat2x2f(i.xform.xy, i.xform.zw);
    let translation = i.xform_tail.xy;
    var localCenter = i.rect.xy + half;
    var size = localSize;
    let translationOnly = abs(i.xform.x - 1.0) < 1e-6 && abs(i.xform.y) < 1e-6
        && abs(i.xform.z) < 1e-6 && abs(i.xform.w - 1.0) < 1e-6;
    let worldCenter = affine * localCenter + translation;
    // At native mask size, align texel centres with pixels. Horizontal
    // subpixel positioning is already baked into the sampled outline.
    if translationOnly && i.kind == GLYPH && abs(size.x * camera.zoom - i.radii.z) < 0.001 {
        let origin = (worldCenter - half) * camera.zoom + camera.translation;
        let snapped = round(origin);
        localCenter += (snapped - origin) / camera.zoom;
    }
    if abs(i.xform.y) < 1e-6 && abs(i.xform.z) < 1e-6 && i.kind == OUTLINE {
        let origin = (worldCenter - half) * camera.zoom + camera.translation;
        let far = (worldCenter + half) * camera.zoom + camera.translation;
        let snappedOrigin = round(origin);
        let snappedFar = round(far);
        localCenter = transpose(affine) * (((snappedOrigin + snappedFar) * 0.5 - camera.translation) / camera.zoom - translation);
        size = max(snappedFar - snappedOrigin, vec2f(0.0)) / camera.zoom;
    }
    if translationOnly && i.kind == HANDLE {
        let radius = round(4.0 * camera.scale);
        localCenter = (round(worldCenter * camera.zoom + camera.translation) - camera.translation)
            / camera.zoom - translation;
        size = vec2f(radius * 2.0) / camera.zoom;
    }
    let corners = array(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
    let margin = select(1.0 / camera.zoom + select(i.outer + 4.0*i.sigma, 0.0, i.kind == INNER_SHADOW), 0.0, i.kind == GLYPH || i.kind == COLOR_GLYPH);
    let local_points = corners[vertex] * (0.5 * size + margin);
    let lp = localCenter + local_points;
    let local = local_points * camera.zoom;
    let world = affine * lp + translation;
    let pixel = world * camera.zoom + camera.translation;
    let clip = (pixel / camera.size * 2.0 - 1.0) * vec2f(1,-1);
    return Vertex(vec4f(clip,0,1), local, 0.5*size*camera.zoom, index, world);
}

@vertex fn pathVs(@location(0) point: vec2f, @builtin(instance_index) index: u32) -> Vertex {
    let i = instances[index];
    let world = mat2x2f(i.xform.xy, i.xform.zw)*point + i.xform_tail.xy;
    let pixel = world * camera.zoom + camera.translation;
    let clip = (pixel / camera.size * 2.0 - 1.0) * vec2f(1,-1);
    let half = i.rect.zw * 0.5 * camera.zoom;
    return Vertex(vec4f(clip,0,1), point*camera.zoom-half, half, index, world);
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
    if b.mode >= 2u {
        let natural = b.image.zw;
        let ratio = size / natural;
        var extent = size;
        var matrix = mat2x2f(1.,0.,0.,1.);
        var offset = vec2f(0.);
        if b.mode <= 3u {
            extent = natural * select(min(ratio.x,ratio.y),max(ratio.x,ratio.y),b.mode == 2u);
            offset = 0.5*(1.-size/extent);
        } else {
            if b.mode == 5u { extent = natural*camera.zoom; }
            matrix = mat2x2f(b.axis.xy,b.axis.zw);
            offset = b.image.xy;
        }
        let uv = matrix*(p/extent)+offset;
        if b.mode != 5u && (any(uv < vec2f(0.)) || any(uv > vec2f(1.))) { return vec4f(0.); }
        // Explicit gradients remain valid inside a variable-length fill loop.
        let step = 1./extent;
        return textureSampleGrad(atlas,atlasSampler,uv,matrix[0]*step.x,matrix[1]*step.y)*bitcast<f32>(b.color);
    }
    if b.count == 0u { return premul(b.color); }
    let axis = (b.axis.zw-b.axis.xy)*size;
    let delta = p-b.axis.xy*size;
    let denom = max(dot(axis,axis),1e-20);
    var t = dot(delta,axis)/denom;
    if b.mode != 0u { t = length(delta)/sqrt(denom); }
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

fn clipCoverage(world: vec2f, first: u32) -> f32 {
    var coverage = 1.0;
    var ci = first;
    for (var depth = 0u; depth < 8u && ci != 0u && ci != u32(camera.pad.y); depth++) {
        let c = clips[ci - 1u];
        let q = vec2f(dot(c.inv0.xyz, vec3f(world, 1.0)), dot(c.inv1.xyz, vec3f(world, 1.0)));
        let ch = c.size * 0.5;
        let cd = roundedBox(q - ch, ch, c.radii);
        coverage *= saturate(0.5 - cd / max(fwidth(cd), 0.0001));
        ci = c.parent;
    }
    return coverage;
}

fn fills(i: Instance, point: vec2f, size: vec2f) -> vec4f {
    var fill = vec4f(0);
    for(var j=0u; j<i.count; j++) {
        let c = paint(i.first+j,point,size);
        fill = c + fill*(1.0-c.a);
    }
    return fill;
}

@fragment fn pathFs(v: Vertex) -> @location(0) vec4f {
    let i = instances[v.index];
    return fills(i,v.local+v.halfSize,2.0*v.halfSize)*i.opacity*clipCoverage(v.world,i.clip);
}

@fragment fn fs(v: Vertex) -> @location(0) vec4f {
    let i = instances[v.index];
    let h = v.halfSize;
    let p = v.local;
    if i.kind == GLYPH || i.kind == COLOR_GLYPH {
        // Glyphs reuse radii for the atlas rectangle and first for RGBA.
        let texel = i.radii.xy + (p+h)/(2.0*h) * i.radii.zw;
        if i.kind == COLOR_GLYPH {
            let rgba = textureSampleLevel(colorAtlas, atlasSampler, texel/vec2f(textureDimensions(colorAtlas)), 0.0);
            let coverage = clipCoverage(v.world, i.clip);
            if camera.pad.x == 1.0 { return vec4f(rgba.a * coverage); }
            return rgba * (i.opacity * coverage);
        }
        let mask = textureSampleLevel(atlas, atlasSampler, texel/vec2f(textureDimensions(atlas)), 0.0).r;
        if camera.pad.x == 1.0 {return vec4f(mask*clipCoverage(v.world,i.clip));}
        return premul(i.first)*(mask*i.opacity*clipCoverage(v.world, i.clip));
    }
    if i.kind == STEM {
        return vec4f(0.08,0.49,1.0,1.0) * saturate(1.0 - abs(p.y) - max(abs(p.x) - h.x, 0.0));
    }
    let r = i.radii*camera.zoom;
    var d = roundedBox(p,h,r);
    if i.ellipse != 0u { d = ellipse(p,h); }
    let aa = max(fwidth(d),0.0001);
    let coverage = saturate(0.5-d/aa);
    if camera.pad.x == 1.0 { return vec4f(select(0.0,1.0,d <= 0.0)*clipCoverage(v.world,i.clip)); }
    if i.kind == OUTLINE || i.kind == HANDLE {
        let blue = vec4f(0.08,0.49,1.0,1.0);
        if d < -1.0 && i.kind == HANDLE { return select(vec4f(1), blue, i.first != 0u); }
        return blue*select(0.0,1.0,d < 0.0 && d >= -1.0);
    }
    if i.kind == TEXT_MARK {
        return vec4f(0.08, 0.49, 1.0, 1.0) * (i.opacity * coverage);
    }
    if i.kind == MARQUEE {
        let fill = vec4f(0.08, 0.49, 1.0, 0.10);
        let edge = vec4f(0.08, 0.49, 1.0, 1.0);
        return select(fill, edge, d >= -1.0 / camera.zoom);
    }
    if i.kind == INNER_SHADOW {
        let spread = i.outer * camera.zoom;
        let hi = h - spread;
        let q = p - bitcast<vec2f>(vec2u(i.pad0,i.pad1))*camera.zoom;
        let sigma = i.sigma*camera.zoom;
        var inset = 0.0;
        if min(hi.x,hi.y) > 0.0 {
            let ri = clamp(select(vec4f(0), r-spread, r>vec4f(0)), vec4f(0), vec4f(min(hi.x,hi.y)));
            var sd = roundedBox(q,hi,ri);
            if i.ellipse != 0u { sd = ellipse(q,hi); }
            inset = saturate(0.5-sd/aa);
            if sigma > 0.0 {
                if i.ellipse != 0u { inset = cdf(-sd/sigma); }
                else { inset = boxShadow(q,hi,ri,sigma); }
            }
        }
        return premul(brushes[i.first].color)*(saturate(1.0-inset)*coverage*i.opacity*clipCoverage(v.world,i.clip));
    }
    if i.kind == SHADOW {
        let sigma = i.sigma*camera.zoom;
        var mask = coverage;
        if sigma > 0.0 {
            if i.ellipse != 0u { mask = cdf(-d/sigma); }
            else { mask = boxShadow(p,h,r,sigma); }
        }
        return premul(brushes[i.first].color)*(mask*i.opacity*clipCoverage(v.world,i.clip));
    }
    // Overlay shapes carry an inline solid in first, like GLYPH. They
    // don't depend on the cached document brush buffer.
    if i.pad0 == 1u {
        return premul(i.first)*(coverage*i.opacity*clipCoverage(v.world,i.clip));
    }
    let fill = fills(i,p+h,2.0*h);
    var color = fill*coverage;
    if i.stroke > 0.0 {
        let outer = saturate(0.5+(i.outer*camera.zoom-d)/aa);
        let inner = saturate(0.5+((i.outer-i.stroke)*camera.zoom-d)/aa);
        let stroke = paint(i.first+i.count,p+h,2.0*h);
        // Only the part inside the fill occludes it. This avoids a seam
        // where the two AA ramps meet for an outside stroke.
        color = stroke*(outer-inner) + fill*(coverage-stroke.a*(coverage-inner));
    }
    return color*i.opacity*clipCoverage(v.world, i.clip);
}
