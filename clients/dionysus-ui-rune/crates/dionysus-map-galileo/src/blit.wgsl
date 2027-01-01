@group(0) @binding(0) var map: texture_2d<f32>;
override LINEAR: bool;

struct At { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> }

// One triangle over the viewport, which is the slot.
@vertex fn vs(@builtin(vertex_index) i: u32) -> At {
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return At(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment fn fs(at: At) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(map));
    let c = textureLoad(map, clamp(vec2<i32>(at.uv * vec2<f32>(size)), vec2(0), size - 1), 0).rgb;
    // The map's texture holds sRGB-encoded colours; Rune asks for linear ones unless it blends in sRGB.
    let lin = select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
    return vec4(select(c, lin, LINEAR), 1.0);
}
