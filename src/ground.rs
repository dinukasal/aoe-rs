//! Ground, water and fog of war, drawn per pixel by a fragment shader that
//! reads the map from a small texture (one texel per tile).

use std::cell::RefCell;

use macroquad::prelude::*;

use crate::game::Game;
use crate::map::Terrain;
use crate::util::{Camera as IsoCamera, MAP_H, MAP_W};

const VERTEX: &str = r#"#version 100
attribute vec3 position;
varying highp vec2 pos;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    pos = position.xy;
    gl_Position = Projection * Model * vec4(position, 1.0);
}"#;

/// Shared by both passes: screen pixel -> tile, noise and smooth map lookups.
const COMMON: &str = r#"#version 100
precision highp float;
varying highp vec2 pos;
uniform sampler2D Map;
uniform vec4 View;
uniform vec4 Size;

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
float fbm(vec2 p) {
    return noise(p) * 0.55 + noise(p * 2.03 + 17.1) * 0.29 + noise(p * 4.1 - 9.7) * 0.16;
}
vec2 tile() {
    vec2 s = (pos - Size.xy * 0.5) / View.z + View.xy;
    float a = s.x / 32.0;
    float b = s.y / 16.0;
    return vec2(a + b, b - a) * 0.5;
}
vec4 cubic(float v) {
    vec4 n = vec4(1.0, 2.0, 3.0, 4.0) - v;
    vec4 s = n * n * n;
    float x = s.x;
    float y = s.y - 4.0 * s.x;
    float z = s.z - 4.0 * s.y + 6.0 * s.x;
    return vec4(x, y, z, 6.0 - x - y - z) / 6.0;
}
// Bicubic B-spline lookup, so tile borders become smooth curves.
vec4 lookup(vec2 p) {
    p -= 0.5;
    vec2 f = fract(p);
    p -= f;
    vec4 xc = cubic(f.x);
    vec4 yc = cubic(f.y);
    vec4 s = vec4(xc.xz + xc.yw, yc.xz + yc.yw);
    vec4 o = (p.xxyy + vec4(-0.5, 1.5, -0.5, 1.5) + vec4(xc.yw, yc.yw) / s) / Size.zzww;
    float sx = s.x / (s.x + s.y);
    float sy = s.z / (s.z + s.w);
    return mix(mix(texture2D(Map, o.yw), texture2D(Map, o.xw), sx),
               mix(texture2D(Map, o.yz), texture2D(Map, o.xz), sx), sy);
}
"#;

const GROUND: &str = r#"
void main() {
    vec2 p = tile();
    float t = View.w;
    vec2 edge = min(p, Size.zw - p);
    float inside = clamp(min(edge.x, edge.y) * 3.0, 0.0, 1.0);
    if (inside <= 0.0) {
        gl_FragColor = vec4(0.02, 0.025, 0.05, 1.0);
        return;
    }
    // Wobble the lookup so shores and dirt edges look natural.
    vec2 wob = vec2(fbm(p * 1.3), fbm(p * 1.3 + 40.0)) - 0.5;
    vec4 m = lookup(p + wob * 0.75);
    float ford = smoothstep(0.35, 0.6, m.b);
    float broad = fbm(p * 0.13);
    float patchy = fbm(p * 0.45 + 7.0);
    // Screen-aligned coordinates for blades of grass and ripples.
    vec2 s = vec2(p.x - p.y, p.x + p.y);
    float fine = clamp(View.z * 1.1 - 0.3, 0.0, 1.0);
    float grain = noise(s * vec2(17.0, 9.0)) - 0.5;
    float blades = noise(s * vec2(46.0, 11.0)) - 0.5;

    vec3 lush = vec3(0.27, 0.45, 0.15);
    vec3 dry = vec3(0.55, 0.56, 0.24);
    vec3 grass = mix(lush, dry, smoothstep(0.42, 0.75, broad) * 0.8);
    grass = mix(grass, vec3(0.19, 0.36, 0.13), smoothstep(0.52, 0.72, patchy) * 0.55);
    grass *= 0.98 + 0.22 * grain + 0.34 * blades * fine;

    vec3 dirt = mix(vec3(0.50, 0.37, 0.23), vec3(0.64, 0.50, 0.33), patchy);
    float pebble = noise(p * 13.0);
    dirt *= 0.95 + 0.20 * grain + 0.28 * smoothstep(0.76, 0.84, pebble) - 0.20 * smoothstep(0.70, 0.76, pebble) * fine;
    vec3 col = mix(grass, dirt, smoothstep(0.32, 0.58, m.g + grain * 0.22));

    // Beach, damp towards the waterline, which breathes with the swell.
    float wet = m.r + sin(t * 0.9 + p.x * 0.8 + p.y * 0.6) * 0.012;
    vec3 sand = vec3(0.80, 0.70, 0.48) * (0.95 + 0.16 * grain + 0.10 * blades * fine);
    col = mix(col, sand, smoothstep(0.20, 0.34, wet + grain * 0.05));
    col *= 1.0 - 0.30 * smoothstep(0.38, 0.47, wet);

    float w = smoothstep(0.465, 0.485, wet);
    if (w > 0.0) {
        float deep = smoothstep(0.47, 1.0, m.r) * (0.80 + 0.35 * broad);
        vec3 water = mix(vec3(0.30, 0.66, 0.64), vec3(0.09, 0.36, 0.50), smoothstep(0.0, 0.55, deep));
        water = mix(water, vec3(0.045, 0.20, 0.36), smoothstep(0.45, 1.05, deep));
        // Two crossing wave trains give highlights and troughs.
        float a = noise(s * vec2(2.2, 6.0) + vec2(t * 0.35, t * 0.55));
        float b = noise(s * vec2(3.1, 8.5) - vec2(t * 0.45, -t * 0.30));
        float ripple = a + b - 1.0;
        water *= 1.0 + 0.24 * ripple;
        water += vec3(0.75, 0.88, 0.92) * smoothstep(0.52, 0.80, ripple) * 0.45;
        // Surf: a bright waterline and rings that roll in and break up.
        float shore = 1.0 - smoothstep(0.47, 0.72, m.r);
        float ring = sin(m.r * 58.0 + t * 1.5 + a * 3.0);
        float foam = smoothstep(0.55, 0.95, ring) * shore * smoothstep(0.35, 0.6, b);
        foam = max(foam, 1.0 - smoothstep(0.0, 0.035, m.r - 0.48 - a * 0.025));
        water = mix(water, vec3(0.93, 0.97, 0.96), foam * 0.72 * (1.0 - ford));
        // Fords: a gravel bar with stepping stones just under the surface.
        vec2 cell = p * 3.2;
        vec2 id = floor(cell);
        vec2 off = fract(cell) - 0.5 - (vec2(hash(id), hash(id + 9.0)) - 0.5) * 0.35;
        float r = 0.27 + 0.16 * hash(id + 3.0);
        float stone = 1.0 - smoothstep(r - 0.09, r, length(off));
        vec3 bar = mix(vec3(0.60, 0.60, 0.46) * (0.94 + 0.12 * ripple), vec3(0.70, 0.68, 0.62) * (0.80 + 0.35 * hash(id) - off.y * 0.5), stone);
        water = mix(water, bar, ford * 0.92);
        col = mix(col, water, w);
    }
    // Rolling light and drifting cloud shadows.
    float slope = fbm(p * 0.22 + vec2(0.35, -0.35)) - fbm(p * 0.22);
    col *= 1.0 + slope * 1.1 * (1.0 - w);
    col *= 1.0 - 0.20 * smoothstep(0.52, 0.78, fbm(p * 0.075 + vec2(t * 0.013, -t * 0.009)));
    gl_FragColor = vec4(mix(vec3(0.02, 0.025, 0.05), col, inside), 1.0);
}"#;

const FOG: &str = r#"
void main() {
    vec2 p = tile();
    float a = lookup(p).a;
    // Ragged, cloud-like border on unexplored land.
    a += (fbm(p * 0.9 + View.w * 0.03) - 0.5) * 0.45 * a * (1.0 - a) * 2.0;
    gl_FragColor = vec4(0.02, 0.025, 0.05, clamp(a, 0.0, 1.0));
}"#;

struct Ground {
    ground: Material,
    fog: Material,
    image: Image,
    map: Texture2D,
}

thread_local! {
    static CACHE: RefCell<Option<Ground>> = const { RefCell::new(None) };
}

fn material(fragment: &str) -> Material {
    load_material(
        ShaderSource::Glsl { vertex: VERTEX, fragment: &format!("{COMMON}{fragment}") },
        MaterialParams {
            pipeline_params: PipelineParams {
                color_blend: Some(miniquad::BlendState::new(
                    miniquad::Equation::Add,
                    miniquad::BlendFactor::Value(miniquad::BlendValue::SourceAlpha),
                    miniquad::BlendFactor::OneMinusValue(miniquad::BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("View", UniformType::Float4),
                UniformDesc::new("Size", UniformType::Float4),
            ],
            textures: vec!["Map".to_owned()],
        },
    )
    .expect("ground shader failed to compile")
}

impl Ground {
    fn new() -> Self {
        let image = Image::gen_image_color(MAP_W as u16, MAP_H as u16, BLANK);
        let map = Texture2D::from_image(&image);
        map.set_filter(FilterMode::Linear);
        Self { ground: material(GROUND), fog: material(FOG), image, map }
    }

    fn pass(&self, material: &Material, g: &Game, cam: &IsoCamera) {
        let c = IsoCamera::iso(cam.center);
        // Wrap time so the noise offsets stay precise in long games.
        material.set_uniform("View", vec4(c.x, c.y, cam.zoom, g.time % 3600.0));
        material.set_uniform("Size", vec4(cam.viewport.x, cam.viewport.y, MAP_W as f32, MAP_H as f32));
        material.set_texture("Map", self.map.clone());
        gl_use_material(material);
        draw_rectangle(0.0, 0.0, cam.viewport.x, cam.viewport.y, WHITE);
        gl_use_default_material();
    }
}

/// Texel for a tile: water, dirt, ford and fog darkness.
fn texel(g: &Game, x: i32, y: i32) -> [u8; 4] {
    let t = g.map.get(x, y);
    let ford = g.ford.get(g.map.idx(x, y)).copied().unwrap_or(false);
    let fog = if g.tile_visible(x, y) {
        0
    } else if g.tile_explored(x, y) {
        122
    } else {
        255
    };
    [
        if t == Terrain::Water { 255 } else { 0 },
        if t == Terrain::Dirt { 255 } else { 0 },
        if t == Terrain::Water && ford { 255 } else { 0 },
        fog,
    ]
}

pub fn draw_ground(g: &Game, cam: &IsoCamera) {
    CACHE.with_borrow_mut(|slot| {
        let s = slot.get_or_insert_with(Ground::new);
        // Uploading stalls until the GPU is done with the texture, so only do
        // it when sight or terrain changed.
        let mut dirty = false;
        for (i, px) in s.image.bytes.chunks_exact_mut(4).enumerate() {
            let t = texel(g, i as i32 % MAP_W, i as i32 / MAP_W);
            dirty |= px != t;
            px.copy_from_slice(&t);
        }
        if dirty {
            s.map.update(&s.image);
        }
        s.pass(&s.ground, g, cam);
    });
}

pub fn draw_fog(g: &Game, cam: &IsoCamera) {
    CACHE.with_borrow(|slot| {
        if let Some(s) = slot {
            s.pass(&s.fog, g, cam);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_texels_encode_terrain_and_fog() {
        let mut g = Game::new(7);
        g.map.set(3, 4, Terrain::Water);
        g.map.set(4, 4, Terrain::Dirt);
        let i = g.map.idx(3, 4);
        g.ford[i] = true;
        assert_eq!(texel(&g, 3, 4)[..3], [255, 0, 255]);
        assert_eq!(texel(&g, 4, 4)[..3], [0, 255, 0]);
        let b = g.bases[0];
        g.update(0.05);
        assert_eq!(texel(&g, b.x as i32, b.y as i32)[3], 0, "home base is in sight");
    }
}
