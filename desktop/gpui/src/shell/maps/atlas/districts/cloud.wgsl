struct Frame {
    plots: array<vec4f,3>,
    hues: array<vec4f,3>,
    camera: vec4f,
    view: vec4f,
    params: vec4f,
    sky: vec4f,
    tint: vec4f,
    signals: array<vec4f,31>,
    sites: array<vec4f,31>,
}
@group(0) @binding(0) var<uniform> frame: Frame;

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) world: vec4f,
    @location(1) normal: vec4f,
    @location(2) color: vec4f,
}

@vertex fn project(@location(0) pos: vec4f, @location(1) normal: vec4f, @location(2) color: vec4f) -> Varying {
    let c = frame.camera;
    let mark = frame.signals[u32(pos.w)];
    let y = pos.y + max(mark.w,0.) * 14.;
    let dz = dot(pos.xz, vec2f(-c.y,c.x));
    let xy = vec2f(dot(pos.xz,c.xy), c.w*dz - c.z*y);
    let depth = select(0.5 - (c.z*dz+c.w*y)/8000., 0.999, normal.w == 5.);
    return Varying(vec4f(xy*frame.view.xy+frame.view.zw, depth, 1.), vec4f(pos.x,y,pos.z,pos.w), normal, color);
}

@fragment fn shade(v: Varying) -> @location(0) vec4f {
    let t = frame.params.x;
    let light = normalize(vec3f(-0.85+0.5*sin(t*0.45),1.,0.55+0.6*cos(t*0.45)));
    let c = frame.camera;
    let eye = vec3f(-c.y*c.z,c.w,c.x*c.z);
    let xz = v.world.xz;
    let mat = v.normal.w;
    let id = u32(round(v.world.w));
    let mark = frame.signals[id];
    let base = v.color.rgb;
    let uv = vec2f(xz.x-xz.y,xz.x+xz.y);
    let spacing = select(32.,56.,mat>4.5);
    let edge = abs(fract(uv/spacing+0.5)-0.5)*spacing/max(fwidth(uv),vec2f(0.001));
    let grid = 1.-smoothstep(0.,1.05,min(edge.x,edge.y));
    if mat > 4.5 {
        let falloff = exp(-dot(xz,xz)/520000.);
        let fog = (0.042+grid*0.125)*falloff;
        var sky = mix(frame.sky.rgb,frame.tint.rgb,fog);
        for(var i=0u;i<3u;i++){
            let plot=frame.plots[i];
            let d=abs(xz-plot.xy);
            let offset=(d.x+d.y-plot.z)/max(plot.z,1.);
            let halo=exp(-3.0*offset*offset);
            sky=mix(sky,frame.hues[i].rgb,plot.w*halo*(0.19+0.02*cos(t)));
        }
        return vec4f(sky,1.);
    }
    if mat > 3.5 {
        let pulse = pow(max(0.,cos((xz.x+xz.y*0.56)*0.042-t*3.)),12.);
        return vec4f(base*(0.8+pulse*0.6)+pulse*0.55,1.);
    }
    if mat > 2.5 {
        var col = base * (0.82+grid*0.27);
        for(var i=1u;i<=u32(frame.params.y);i++) {
            let site = frame.sites[i];
            let d = (xz-site.xy)/site.z;
            let shadow = length(d+light.xz*24.);
            let r = length(d);
            let signal = frame.signals[i];
            col *= 1.-0.62*(1.-smoothstep(9.,47.,shadow));
            col += base*0.19*exp(-r*r/2700.);
            let ring = 1.-smoothstep(1.,3.,abs(r-36.));
            col = mix(col,signal.rgb,max(signal.w,0.)*(0.85*ring+0.55*exp(-r*r/1600.)));
        }
        return vec4f(col,1.);
    }
    let n = select(-v.normal.xyz,v.normal.xyz,dot(v.normal.xyz,eye)>0.);
    let diffuse = max(0.,dot(n,light));
    let spec = pow(max(0.,dot(n,normalize(light+eye))),24.);
    let rim = pow(1.-clamp(dot(n,eye),0.,1.),3.);
    var col = base*(0.71+0.49*diffuse+0.10*n.y)+vec3f(spec*0.38+rim*0.13);
    if mat > 1.5 { col = base*(1.09+0.08*sin(t*2.+xz.x*0.08)); }
    if id > 0u {
        col = mix(col,mark.rgb*(0.78+diffuse*0.5),max(mark.w,0.)*select(0.48,0.96,mat>1.5));
        col = mix(col,frame.sky.rgb,0.54*max(-mark.w,0.));
        col += frame.sites[id].w*(0.17+rim*0.45);
    }
    return vec4f(col,1.);
}
