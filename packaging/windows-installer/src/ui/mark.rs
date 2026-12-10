// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/mark.rs
// Responsibility:   Art of the wizard: the mark and the name of Danaco Nurt, rasterised from the paths of the identity into textures.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Art of the wizard.
//!
//! The paths come from the files of the identity that the repository holds
//! (`branding/svg/lockup-horizontal-color-dark.svg` and `branding/identity.json`); nothing
//! is redrawn. A path is flattened to polygons and rasterised with an anti-aliasing of 4 x
//! the rows and the exact coverage of the columns, so that the mark is sharp at the scale of
//! the display. The textures are made once per display scale.

use eframe::egui::{Color32, Context, TextureHandle, Vec2, vec2};

use super::raster::{
    GOLD_METAL, SILVER_METAL, Stops, blend, coverage, hex, metal_at, premultiplied, texture,
};
use super::svg_path::{Poly, bounds, parse_path, paths_of};

/// Lockup of the identity for dark grounds: the mark (silver and gold) and the name.
static LOCKUP: &str = include_str!("../../../../branding/svg/lockup-horizontal-color-dark.svg");

/// Identity: the paths of the mark on the grid of 96.
static IDENTITY: &str = include_str!("../../../../branding/identity.json");

/// Box of the lockup in its own units: `viewBox="0 -157 1088.836 220"`.
pub(crate) const LOCKUP_BOX: (f32, f32, f32, f32) = (0.0, -157.0, 1088.836, 220.0);

/// Centre of the mark in the units of the lockup.
pub(crate) const MARK_CENTER: (f32, f32) = (96.4, -47.0);

/// A texture with its place: `origin` is the corner of its box in the units of the source and `size`
/// is the size of the box in the units of the source.
#[derive(Clone)]
pub(crate) struct Image {
    /// The texture.
    pub(crate) texture: TextureHandle,
    /// Corner of the box in the units of the source.
    pub(crate) origin: Vec2,
    /// Size of the box in the units of the source.
    pub(crate) size: Vec2,
}

/// The textures of the wizard.
pub(crate) struct Art {
    /// Display scale that the textures were made for.
    pub(crate) scale: f32,
    /// The lockup of the rail, flat tones; the box is the viewBox of the lockup.
    pub(crate) rail_lockup: Image,
    /// The mark at 56 points on the grid of 96, flat tones (Finish and Removed).
    pub(crate) seal: Image,
    /// Silver chevron of the splash, metal, at the scale 1 of the lockup.
    pub(crate) metal_back: Image,
    /// Gold chevron of the splash, metal, at the scale 1 of the lockup.
    pub(crate) metal_forward: Image,
    /// White coverage of the silver chevron, for the glint.
    pub(crate) mask_back: Image,
    /// White coverage of the gold chevron, for the glint.
    pub(crate) mask_forward: Image,
    /// The word Danaco, flat tone, at the scale 0.5 of the lockup.
    pub(crate) name_light: Image,
    /// The word Nurt, flat tone, at the scale 0.5 of the lockup.
    pub(crate) name_strong: Image,
}

impl Art {
    /// Makes the textures for a display scale (pixels per point).
    pub(crate) fn new(context: &Context, scale: f32) -> Self {
        let scale = scale.max(1.0);
        let paths = paths_of(LOCKUP);
        let polygons: Vec<Vec<Poly>> = paths.iter().map(|(_, d)| parse_path(d)).collect();
        let fill: Vec<[u8; 3]> = paths.iter().map(|(color, _)| hex(color)).collect();
        // The splash: the two chevrons with the metal gradients at the scale 1 of the lockup.
        let metal = |index: usize, stops: Stops, name: &str, mask: bool| {
            metal_image(context, &polygons[index], stops, mask, name, scale)
        };
        Self {
            scale,
            rail_lockup: rail_image(context, &polygons, &fill, scale),
            seal: seal_image(context, scale),
            metal_back: metal(0, SILVER_METAL, "nurt-metal-back", false),
            metal_forward: metal(1, GOLD_METAL, "nurt-metal-forward", false),
            mask_back: metal(0, SILVER_METAL, "nurt-mask-back", true),
            mask_forward: metal(1, GOLD_METAL, "nurt-mask-forward", true),
            name_light: name_image(context, &polygons[2], fill[2], "nurt-name-light", scale),
            name_strong: name_image(context, &polygons[3], fill[3], "nurt-name-strong", scale),
        }
    }
}

/// Colour of a pixel of flat shapes in layers: each coverage over the ones before it.
fn layered(covers: &[Vec<f32>], colors: &[[u8; 3]], pixel: usize) -> Color32 {
    let mut out = Color32::TRANSPARENT;
    for (index, cover) in covers.iter().enumerate() {
        let c = cover[pixel];
        if c > 0.0 {
            out = blend(out, premultiplied(colors[index], c));
        }
    }
    out
}

/// The lockup of the rail: the whole lockup in flat tones at 150 points of width.
fn rail_image(context: &Context, polygons: &[Vec<Poly>], fill: &[[u8; 3]], scale: f32) -> Image {
    let rail_scale = 150.0 / LOCKUP_BOX.2 * scale;
    let (rw, rh) = (
        (LOCKUP_BOX.2 * rail_scale).ceil() as usize,
        (LOCKUP_BOX.3 * rail_scale).ceil() as usize,
    );
    let covers: Vec<Vec<f32>> = polygons
        .iter()
        .map(|polygon| coverage(polygon, [LOCKUP_BOX.0, LOCKUP_BOX.1], rail_scale, rw, rh))
        .collect();
    let rail = texture(context, "nurt-rail-lockup", rw, rh, |x, y| {
        layered(&covers, fill, y * rw + x)
    });
    Image {
        texture: rail,
        origin: vec2(LOCKUP_BOX.0, LOCKUP_BOX.1),
        size: vec2(LOCKUP_BOX.2, LOCKUP_BOX.3),
    }
}

/// A chevron of the splash with a metal gradient at the scale 1 of the lockup, or its white
/// coverage when `mask` is set.
fn metal_image(
    context: &Context,
    polygons: &[Poly],
    stops: Stops,
    mask: bool,
    name: &str,
    scale: f32,
) -> Image {
    let b = bounds(polygons);
    let (x0, y0) = (b[0].floor(), b[1].floor());
    let (w, h) = (
        ((b[2].ceil() - x0) * scale) as usize + 1,
        ((b[3].ceil() - y0) * scale) as usize + 1,
    );
    let cover = coverage(polygons, [x0, y0], scale, w, h);
    let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
    let tex = texture(context, name, w, h, |x, y| {
        let c = cover[y * w + x];
        if mask {
            return premultiplied([255, 255, 255], c);
        }
        let u = ((x as f32 + 0.5) / scale + x0 - b[0]) / bw;
        let v = ((y as f32 + 0.5) / scale + y0 - b[1]) / bh;
        premultiplied(metal_at(stops, u, v), c)
    });
    Image {
        texture: tex,
        origin: vec2(x0, y0),
        size: vec2(w as f32 / scale, h as f32 / scale),
    }
}

/// A word of the name in a flat tone at the scale 0.5 of the lockup.
fn name_image(
    context: &Context,
    polygons: &[Poly],
    color: [u8; 3],
    label: &str,
    scale: f32,
) -> Image {
    let b = bounds(polygons);
    let s = 0.5 * scale;
    let (x0, y0) = (b[0].floor() - 1.0, b[1].floor() - 1.0);
    let (w, h) = (
        ((b[2].ceil() + 1.0 - x0) * s) as usize + 2,
        ((b[3].ceil() + 1.0 - y0) * s) as usize + 2,
    );
    let cover = coverage(polygons, [x0, y0], s, w, h);
    let tex = texture(context, label, w, h, |x, y| {
        premultiplied(color, cover[y * w + x])
    });
    Image {
        texture: tex,
        origin: vec2(x0, y0),
        size: vec2(w as f32 / s, h as f32 / s),
    }
}

/// The seal: the mark on the grid of 96, at 56 points, in flat tones.
fn seal_image(context: &Context, scale: f32) -> Image {
    let (back, forward) = seal_paths();
    let seal_polygons = [parse_path(&back), parse_path(&forward)];
    let seal_scale = 56.0 / 96.0 * scale;
    let side = (56.0 * scale).ceil() as usize;
    let seal_covers: Vec<Vec<f32>> = seal_polygons
        .iter()
        .map(|polygon| coverage(polygon, [0.0, 0.0], seal_scale, side, side))
        .collect();
    let seal_colors = [hex("#DDE1E6"), hex("#C9A15A")];
    let seal_tex = texture(context, "nurt-seal", side, side, |x, y| {
        layered(&seal_covers, &seal_colors, y * side + x)
    });
    Image {
        texture: seal_tex,
        origin: vec2(0.0, 0.0),
        size: vec2(96.0, 96.0),
    }
}

/// The paths of the two chevrons of the mark on the grid of 96, from the identity.
fn seal_paths() -> (String, String) {
    let value: serde_json::Value = serde_json::from_str(IDENTITY).unwrap_or_default();
    let take = |key: &str| {
        value["mark"]["paths_main"][key]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    (take("left"), take("right"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the lockup has four paths with the tones of the identity and that the seal has both chevrons.
    #[test]
    fn the_lockup_has_four_paths_and_the_mark_is_two_chevrons() {
        let paths = paths_of(LOCKUP);
        assert_eq!(paths.len(), 4);
        assert_eq!(paths[0].0, "#DDE1E6");
        assert_eq!(paths[1].0, "#C9A15A");
        let (back, forward) = seal_paths();
        assert!(!parse_path(&back).is_empty() && !parse_path(&forward).is_empty());
    }

    /// Checks that a square covers its pixels fully and half pixels by half.
    #[test]
    fn a_square_covers_its_area() {
        let square = vec![vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]];
        let cover = coverage(&square, [0.0, 0.0], 1.0, 4, 4);
        assert!(cover.iter().all(|c| (c - 1.0).abs() < 1e-3));
        let half = coverage(&square, [-0.5, 0.0], 1.0, 5, 4);
        assert!((half[0] - 0.5).abs() < 1e-3 && (half[1] - 1.0).abs() < 1e-3);
    }

    /// Checks that a hole drawn in the opposite direction stays empty under the non-zero rule.
    #[test]
    fn a_hole_is_not_filled() {
        let outer = vec![[0.0, 0.0], [6.0, 0.0], [6.0, 6.0], [0.0, 6.0]];
        let hole = vec![[2.0, 2.0], [2.0, 4.0], [4.0, 4.0], [4.0, 2.0]];
        let cover = coverage(&[outer, hole], [0.0, 0.0], 1.0, 6, 6);
        assert!(cover[3 * 6 + 3].abs() < 1e-3 && (cover[0] - 1.0).abs() < 1e-3);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
