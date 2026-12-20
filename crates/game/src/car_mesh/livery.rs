use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::design::LiveryDesign;

pub const LIVERY_SIZE: usize = 1024;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn sd_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = (pa.dot(ba) / ba.dot(ba).max(1e-6)).clamp(0.0, 1.0);
    (pa - ba * h).length()
}

fn sd_ellipse_ring(p: Vec2, center: Vec2, rx: f32, ry: f32, thickness: f32) -> f32 {
    let q = Vec2::new((p.x - center.x) / rx, (p.y - center.y) / ry);
    let len = q.length();
    let d_approx = (len - 1.0) * rx.min(ry);
    d_approx.abs() - thickness
}

/// Evaluates SDF for a single uppercase motorsport digit centered at `Vec2::ZERO`
/// within `[-0.22, 0.22] x [-0.44, 0.44]`. Negative = inside digit ink.
fn sd_digit(p: Vec2, ch: char) -> f32 {
    match ch {
        '0' => sd_ellipse_ring(p, Vec2::ZERO, 0.19, 0.36, 0.072),
        '1' => {
            let stem = sd_segment(p, Vec2::new(0.0, -0.42), Vec2::new(0.0, 0.43)) - 0.074;
            let flag = sd_segment(p, Vec2::new(-0.17, 0.29), Vec2::new(0.0, 0.43)) - 0.062;
            let base = sd_segment(p, Vec2::new(-0.14, -0.42), Vec2::new(0.14, -0.42)) - 0.056;
            stem.min(flag).min(base)
        }
        '2' => {
            let top_arc =
                sd_ellipse_ring(p, Vec2::new(0.0, 0.20), 0.18, 0.20, 0.068).max(0.16 - p.y);
            let diag = sd_segment(p, Vec2::new(0.17, 0.16), Vec2::new(-0.17, -0.41)) - 0.070;
            let base = sd_segment(p, Vec2::new(-0.17, -0.41), Vec2::new(0.18, -0.41)) - 0.070;
            top_arc.min(diag).min(base)
        }
        '3' => {
            let upper =
                sd_ellipse_ring(p, Vec2::new(0.0, 0.20), 0.18, 0.19, 0.068).max(-0.03 - p.x);
            let lower =
                sd_ellipse_ring(p, Vec2::new(0.0, -0.20), 0.19, 0.20, 0.068).max(-0.03 - p.x);
            let mid = sd_segment(p, Vec2::new(-0.09, 0.0), Vec2::new(0.08, 0.0)) - 0.064;
            let top_tip = sd_segment(p, Vec2::new(-0.15, 0.32), Vec2::new(0.0, 0.39)) - 0.066;
            let bot_tip = sd_segment(p, Vec2::new(-0.15, -0.32), Vec2::new(0.0, -0.39)) - 0.066;
            upper.min(lower).min(mid).min(top_tip).min(bot_tip)
        }
        '4' => {
            let stem = sd_segment(p, Vec2::new(0.11, -0.42), Vec2::new(0.11, 0.42)) - 0.070;
            let diag = sd_segment(p, Vec2::new(0.11, 0.42), Vec2::new(-0.19, -0.10)) - 0.070;
            let bar = sd_segment(p, Vec2::new(-0.19, -0.10), Vec2::new(0.20, -0.10)) - 0.068;
            stem.min(diag).min(bar)
        }
        '5' => {
            let top = sd_segment(p, Vec2::new(-0.16, 0.40), Vec2::new(0.16, 0.40)) - 0.070;
            let left = sd_segment(p, Vec2::new(-0.16, 0.40), Vec2::new(-0.16, 0.05)) - 0.070;
            let mid = sd_segment(p, Vec2::new(-0.16, 0.05), Vec2::new(0.03, 0.05)) - 0.066;
            let lower =
                sd_ellipse_ring(p, Vec2::new(0.0, -0.18), 0.19, 0.22, 0.068).max(-0.04 - p.x);
            let bot_tip = sd_segment(p, Vec2::new(-0.16, -0.33), Vec2::new(0.0, -0.40)) - 0.066;
            top.min(left).min(mid).min(lower).min(bot_tip)
        }
        '6' => {
            let loop_6 = sd_ellipse_ring(p, Vec2::new(0.0, -0.18), 0.19, 0.22, 0.068);
            let stem = sd_segment(p, Vec2::new(-0.18, -0.18), Vec2::new(-0.14, 0.27)) - 0.070;
            let tail = sd_segment(p, Vec2::new(-0.14, 0.27), Vec2::new(0.04, 0.41)) - 0.068;
            let cap = sd_segment(p, Vec2::new(0.04, 0.41), Vec2::new(0.15, 0.36)) - 0.066;
            loop_6.min(stem).min(tail).min(cap)
        }
        '7' => {
            let top = sd_segment(p, Vec2::new(-0.18, 0.40), Vec2::new(0.18, 0.40)) - 0.072;
            let diag = sd_segment(p, Vec2::new(0.18, 0.40), Vec2::new(-0.07, -0.42)) - 0.072;
            top.min(diag)
        }
        '8' => {
            let upper = sd_ellipse_ring(p, Vec2::new(0.0, 0.20), 0.17, 0.19, 0.066);
            let lower = sd_ellipse_ring(p, Vec2::new(0.0, -0.20), 0.19, 0.21, 0.068);
            upper.min(lower)
        }
        '9' => {
            let loop_9 = sd_ellipse_ring(p, Vec2::new(0.0, 0.20), 0.19, 0.23, 0.068);
            let stem_9 = sd_segment(p, Vec2::new(0.18, 0.22), Vec2::new(0.14, -0.30)) - 0.072;
            let tail_9 = sd_segment(p, Vec2::new(0.14, -0.30), Vec2::new(-0.06, -0.44)) - 0.070;
            let cap_9 = sd_segment(p, Vec2::new(-0.06, -0.44), Vec2::new(-0.16, -0.39)) - 0.068;
            loop_9.min(stem_9).min(tail_9).min(cap_9)
        }
        _ => 10.0,
    }
}

/// Evaluates SDF for a 1–3 digit racing number in canonical upright roundel space `[-1, 1]^2`.
fn sd_racing_number(p: Vec2, number: &str) -> f32 {
    let mut digits = ['\0'; 3];
    let mut count = 0usize;
    for ch in number.chars() {
        if ch.is_ascii_digit() {
            digits[count] = ch;
            count += 1;
            if count == 3 {
                break;
            }
        }
    }
    match count {
        0 => 10.0,
        1 => sd_digit(p / 1.10, digits[0]) * 1.10,
        2 => {
            let d0 = sd_digit(p - Vec2::new(-0.28, 0.0), digits[0]);
            let d1 = sd_digit(p - Vec2::new(0.28, 0.0), digits[1]);
            d0.min(d1)
        }
        _ => {
            let scale = 0.72;
            let d0 = sd_digit((p - Vec2::new(-0.42, 0.0)) / scale, digits[0]) * scale;
            let d1 = sd_digit(p / scale, digits[1]) * scale;
            let d2 = sd_digit((p - Vec2::new(0.42, 0.0)) / scale, digits[2]) * scale;
            d0.min(d1).min(d2)
        }
    }
}

/// Generates a 1024x1024 sRGB GT Cup racing livery texture from a `LiveryDesign`.
#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn make_livery_texture_from_design(livery: &LiveryDesign) -> Image {
    let mut data = vec![0u8; LIVERY_SIZE * LIVERY_SIZE * 4];
    let aa = 1.8 / LIVERY_SIZE as f32;

    let primary = livery.primary_color;
    let secondary = livery.secondary_color;
    let accent = livery.accent_color;
    let carbon = livery.sill_carbon_color;

    let roundel_u = livery.roundel_u;
    let roundel_v_offset = livery.roundel_v_offset;
    let du_rad = 0.062f32 * livery.roundel_scale;
    let dv_rad = 0.111f32 * livery.roundel_scale;

    for py in 0..LIVERY_SIZE {
        let v = (py as f32 + 0.5) / LIVERY_SIZE as f32;
        let v_dist = (v - 0.50).abs();

        for px in 0..LIVERY_SIZE {
            let u = (px as f32 + 0.5) / LIVERY_SIZE as f32;
            let mut col = primary;

            // 1. Dark carbon lower sill/rocker band (blends into side skirts & splitter).
            let sill_mask = smoothstep(livery.sill_band_v - aa, livery.sill_band_v + aa, v_dist);
            col = mix3(col, carbon, sill_mask);

            // 2. Top centerline GT Cup racing stripe + thin dark flanking pinstripes.
            if livery.center_stripe_enabled {
                let hw = livery.center_stripe_half_v;
                if livery.center_pinstripe_enabled {
                    let outer = hw + 0.014;
                    let inner = hw + 0.002;
                    let center_pinstripe = smoothstep(outer + aa, outer - aa, v_dist)
                        * smoothstep(inner - aa, inner + aa, v_dist);
                    col = mix3(col, carbon, center_pinstripe * 0.85);
                }
                let center_stripe = smoothstep(hw + aa, hw - aa, v_dist);
                col = mix3(col, secondary, center_stripe);
            }

            // 3. Sleek diagonal secondary front-fender racing wrap.
            if livery.front_wrap_enabled {
                let front_diag = (u - livery.front_wrap_u) * 1.45 + (v_dist - 0.18) * 0.72;
                let front_wrap = smoothstep(0.08 - aa, 0.08 + aa, front_diag)
                    * smoothstep(0.455 + aa, 0.455 - aa, v_dist)
                    * smoothstep(0.12 - aa, 0.12 + aa, v_dist);
                col = mix3(col, secondary, front_wrap);
            }

            // 4. Subtle dark lower nose intake vent at the very leading lip.
            if livery.nose_grille_tint_enabled {
                let grille_mask = smoothstep(0.986 - aa, 0.986 + aa, u)
                    * smoothstep(0.14 - aa, 0.14 + aa, v_dist)
                    * smoothstep(0.32 + aa, 0.32 - aa, v_dist);
                col = mix3(col, carbon, grille_mask * 0.85);
            }

            // 5. Sweeping GT Cup side flank beltline & lower wedge stripes.
            if livery.beltline_stripe_enabled {
                let belt_center = 0.242 + (u - 0.50) * 0.025;
                let belt_half_w = livery.beltline_stripe_half_w
                    * smoothstep(0.24, 0.36, u)
                    * smoothstep(0.92, 0.78, u);
                let belt_mask = smoothstep(
                    belt_half_w + aa,
                    belt_half_w - aa,
                    (v_dist - belt_center).abs(),
                );
                col = mix3(col, secondary, belt_mask);
            }

            if livery.wedge_pinstripe_enabled {
                let wedge_center = 0.388 - (u - 0.40) * 0.06;
                let wedge_half_w = livery.wedge_pinstripe_half_w
                    * smoothstep(0.32, 0.46, u)
                    * smoothstep(0.84, 0.68, u);
                let wedge_mask = smoothstep(
                    wedge_half_w + aa,
                    wedge_half_w - aa,
                    (v_dist - wedge_center).abs(),
                );
                col = mix3(col, accent, wedge_mask * 0.95);
            }

            // 6. Rear engine deck subtle intake slats.
            if livery.deck_vent_tint_enabled {
                let deck_vent = smoothstep(0.080 - aa, 0.080 + aa, u)
                    * smoothstep(0.130 + aa, 0.130 - aa, u)
                    * smoothstep(0.075 - aa, 0.075 + aa, v_dist)
                    * smoothstep(0.135 + aa, 0.135 - aa, v_dist);
                col = mix3(col, carbon, deck_vent * 0.80);
            }

            // 7. Circular white door number roundel + upright racing number on BOTH sides.
            if livery.door_roundel_enabled && v_dist > 0.18 {
                let is_right = v > 0.50;
                let v_center = if is_right {
                    0.50 + roundel_v_offset
                } else {
                    0.50 - roundel_v_offset
                };

                // Canonical upright coordinates (lx: viewer-left->right, ly: bottom->top).
                let (lx, ly) = if is_right {
                    ((u - roundel_u) / du_rad, (v_center - v) / dv_rad)
                } else {
                    ((roundel_u - u) / du_rad, (v - v_center) / dv_rad)
                };
                let p = Vec2::new(lx, ly);
                let r = p.length();

                let roundel_aa = 0.025;
                let outer_ring = smoothstep(1.06 + roundel_aa, 1.06 - roundel_aa, r);
                let inner_disc = smoothstep(1.00 + roundel_aa, 1.00 - roundel_aa, r);
                col = mix3(col, carbon, outer_ring * 0.85);
                col = mix3(col, secondary, inner_disc);

                if r < 1.0 {
                    let sd_num = sd_racing_number(p, &livery.racing_number);
                    let ink = smoothstep(0.025, -0.025, sd_num);
                    col = mix3(col, carbon, ink);
                }
            }

            let idx = (py * LIVERY_SIZE + px) * 4;
            data[idx] = (col[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = (col[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = (col[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = 255;
        }
    }

    Image::new(
        Extent3d {
            width: LIVERY_SIZE as u32,
            height: LIVERY_SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Generates the default GT Cup racing livery texture.
pub fn make_gt_cup_livery_texture() -> Image {
    make_livery_texture_from_design(&LiveryDesign::default())
}
