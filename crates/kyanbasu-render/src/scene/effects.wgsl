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
@fragment fn fs(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let size=vec2f(textureDimensions(image));
    let xy=p.src.xy+pos.xy*p.src.z;
    let uv=xy/size;
    let coverage=clipped(p.world.xy+pos.xy*p.world.z);
    if p.src.w==0 && (any(xy<vec2f(0)) || any(xy>=size)) {discard;}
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
    if p.mode.x>0 {color=p.tint*color.a;}
    if p.tile.z>0 {color*=1.0-textureSampleLevel(mask,linear,uv,0).a;}
    color*=coverage;
    if p.mode.y>0 {
        let a=textureLoad(mask,vec2i(pos.xy-p.tile.xy),0).a;
        if a==0 {discard;}
        color=mix(textureSampleLevel(original,linear,uv,0),color,a*p.mode.z);
    }
    if p.mode.y==0 {color*=p.mode.z;}
    return vec4f(min(color.rgb,vec3f(color.a)),color.a);
}
