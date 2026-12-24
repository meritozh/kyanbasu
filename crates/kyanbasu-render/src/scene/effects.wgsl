struct Params {
    // Destination pixel -> source texel and document point.
    src: vec4f,
    world: vec4f,
    tint: vec4f,
    filterInfo: vec4f, // sigma, signed spread, axis, clip
    mode: vec4f, // shadow, backdrop, opacity, stop clip
    tile: vec4f,
}
struct Clip { inv0: vec4f, inv1: vec4f, size: vec2f, size_pad: vec2f, radii: vec4f, parent: u32, pad0: u32, pad1: u32, pad2: u32 }
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var mask: texture_2d<f32>;
@group(0) @binding(2) var original: texture_2d<f32>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var<uniform> p: Params;
@group(0) @binding(5) var<storage,read> clips: array<Clip>;

@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4f {
    return vec4f(array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3))[i],0,1);
}
fn clipped(world:vec2f)->f32 {
    var id=u32(p.filterInfo.w);
    var a=1.0;
    for(var i=0u;i<8u && id!=0u && id!=u32(p.mode.w);i++){
        let c=clips[id-1u];
        let h=c.size*0.5;
        let q=vec2f(dot(c.inv0.xyz,vec3f(world,1)),dot(c.inv1.xyz,vec3f(world,1)))-h;
        let pair=select(c.radii.xy,c.radii.wz,q.y>0);
        let r=select(pair.x,pair.y,q.x>0);
        let d=abs(q)-h+r;
        let sd=length(max(d,vec2f(0)))+min(max(d.x,d.y),0.0)-r;
        a*=saturate(0.5-sd/max(fwidth(sd),0.0001));
        id=c.parent;
    }
    return a;
}
fn lum(c: vec3f) -> f32 {
    return 0.3 * c.r + 0.59 * c.g + 0.11 * c.b;
}
fn clipColor(c_in: vec3f) -> vec3f {
    var c = c_in;
    let l = lum(c);
    let n = min(min(c.r, c.g), c.b);
    let x = max(max(c.r, c.g), c.b);
    if n < 0.0 {
        c = l + ((c - l) * l) / max(l - n, 1e-6);
    }
    if x > 1.0 {
        c = l + ((c - l) * (1.0 - l)) / max(x - l, 1e-6);
    }
    return saturate(c);
}
fn setLum(c: vec3f, l: f32) -> vec3f {
    let d = l - lum(c);
    return clipColor(c + vec3f(d));
}
fn sat(c: vec3f) -> f32 {
    return max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}
fn setSat(c: vec3f, s: f32) -> vec3f {
    let range = sat(c);
    if range == 0.0 { return vec3f(0); }
    return (c - min(c.r,min(c.g,c.b))) * (s / range);
}
fn hardLightCh(cb: f32, cs: f32) -> f32 {
    return select(1.0 - 2.0 * (1.0 - cb) * (1.0 - cs), 2.0 * cb * cs, cs <= 0.5);
}
fn softLightD(cb: f32) -> f32 {
    return select(sqrt(cb), ((16.0 * cb - 12.0) * cb + 4.0) * cb, cb <= 0.25);
}
fn softLightCh(cb: f32, cs: f32) -> f32 {
    if cs <= 0.5 {
        return cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb);
    }
    return cb + (2.0 * cs - 1.0) * (softLightD(cb) - cb);
}
fn dodgeCh(cb: f32, cs: f32) -> f32 {
    if cb == 0.0 { return 0.0; }
    if cs >= 1.0 { return 1.0; }
    return min(1.0, cb / (1.0 - cs));
}
fn burnCh(cb: f32, cs: f32) -> f32 {
    if cb >= 1.0 { return 1.0; }
    if cs <= 0.0 { return 0.0; }
    return 1.0 - min(1.0, (1.0 - cb) / cs);
}

fn blendRgb(mode: u32, cb: vec3f, cs: vec3f) -> vec3f {
    switch mode {
        case 1u: { return cb * cs; } // Multiply
        case 2u: { return cb + cs - cb * cs; } // Screen
        case 3u: { return vec3f(hardLightCh(cs.r, cb.r), hardLightCh(cs.g, cb.g), hardLightCh(cs.b, cb.b)); } // Overlay
        case 4u: { return min(cb, cs); } // Darken
        case 5u: { return max(cb, cs); } // Lighten
        case 6u: { return vec3f(dodgeCh(cb.r, cs.r), dodgeCh(cb.g, cs.g), dodgeCh(cb.b, cs.b)); } // ColorDodge
        case 7u: { return vec3f(burnCh(cb.r, cs.r), burnCh(cb.g, cs.g), burnCh(cb.b, cs.b)); } // ColorBurn
        case 8u: { return vec3f(hardLightCh(cb.r, cs.r), hardLightCh(cb.g, cs.g), hardLightCh(cb.b, cs.b)); } // HardLight
        case 9u: { return vec3f(softLightCh(cb.r, cs.r), softLightCh(cb.g, cs.g), softLightCh(cb.b, cs.b)); } // SoftLight
        case 10u: { return abs(cb - cs); } // Difference
        case 11u: { return cb + cs - 2.0 * cb * cs; } // Exclusion
        case 12u: { return setLum(setSat(cs, sat(cb)), lum(cb)); } // Hue
        case 13u: { return setLum(setSat(cb, sat(cs)), lum(cb)); } // Saturation
        case 14u: { return setLum(cs, lum(cb)); } // Color
        case 15u: { return setLum(cb, lum(cs)); } // Luminosity
        default: { return cs; } // Normal (0)
    }
}

fn compositePremul(mode: u32, dst_pm: vec4f, src_pm: vec4f) -> vec4f {
    let as_ = src_pm.a;
    let ab = dst_pm.a;
    if as_ <= 0.0 { return dst_pm; }
    if mode == 0u || ab <= 0.0 {
        let out = src_pm + dst_pm * (1.0 - as_);
        return vec4f(min(out.rgb, vec3f(out.a)), out.a);
    }
    let cs = saturate(src_pm.rgb / as_);
    let cb = saturate(dst_pm.rgb / ab);
    let b = blendRgb(mode, cb, cs);
    let ar = as_ + ab - as_ * ab;
    let cr = (1.0 - ab) * src_pm.rgb + (1.0 - as_) * dst_pm.rgb + (ab * as_) * b;
    return vec4f(clamp(cr, vec3f(0.0), vec3f(ar)), ar);
}

@fragment fn fs(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let size=vec2f(textureDimensions(image));
    let xy=p.src.xy+pos.xy*p.src.z;
    let uv=xy/size;
    let coverage=clipped(p.world.xy+pos.xy*p.world.z);
    let outside = any(xy<vec2f(0)) || any(xy>=size);
    if p.src.w==0 && outside && p.mode.x!=2 {discard;}
    var color=textureSampleLevel(image,linear,uv,0);
    let sigma=p.filterInfo.x;
    let spread=p.filterInfo.y;
    let axis=select(vec2f(1,0),vec2f(0,1),p.filterInfo.z>0);
    if sigma>0.0 {
        var sum=vec4f(0);
        var weight=0.0;
        let n=i32(ceil(3.0*sigma));
        for(var i= -n;i<=n;i++){
            let t=f32(i)/sigma;
            let w=exp(-0.5*t*t);
            let at=xy+axis*f32(i);
            if p.src.w>0 || (all(at>=vec2f(0)) && all(at<size)) {
                sum+=textureSampleLevel(image,linear,at/size,0)*w;
            }
            weight+=w;
        }
        color=sum/weight;
    }
    if spread!=0 {
        let n=i32(ceil(abs(spread)));
        var alpha=color.a;
        for(var i= -n;i<=n;i++){
            let at=xy+axis*clamp(f32(i),-abs(spread),abs(spread));
            let v=select(0.0,textureSampleLevel(image,linear,at/size,0).a,all(at>=vec2f(0)) && all(at<size));
            alpha=select(min(alpha,v),max(alpha,v),spread>0);
        }
        color=vec4f(alpha);
    }
    if p.mode.x==2 {
        let at = (pos.xy-p.tile.xy)*p.world.w;
        let dims = vec2f(textureDimensions(mask));
        if any(at<vec2f(0)) || any(at>=dims) {discard;}
        color=p.tint*textureSampleLevel(mask,linear,at/dims,0).a*select(1.0-color.a,1.0,outside);
    } else if p.mode.x>0 {color=p.tint*color.a;}
    if p.tile.z>0 {color*=1.0-textureSampleLevel(mask,linear,uv,0).a;}
    color*=coverage;
    if p.mode.y>0 {
        let a=textureLoad(mask,vec2i(pos.xy-p.tile.xy),0).a;
        if a==0 {discard;}
        color=mix(textureSampleLevel(original,linear,uv,0),color,a*p.mode.z);
    }
    if p.mode.y==0 {color*=p.mode.z;}
    if p.tile.w>0 {
        return compositePremul(u32(p.tile.w),textureLoad(mask,vec2i(pos.xy-p.tile.xy),0),color);
    }
    return vec4f(min(color.rgb,vec3f(color.a)),color.a);
}
