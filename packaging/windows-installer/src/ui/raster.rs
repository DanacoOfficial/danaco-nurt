// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/raster.rs
// Responsibility:   Rasterisation of the art: the coverage of polygons, the metal gradients of the identity and the textures.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rasterisation of the art.
//!
//! A set of polygons is rasterised with an anti-aliasing of 4 x the rows and the exact coverage
//! of the columns; the colours are premultiplied.

use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};

use super::svg_path::Poly;

/// Coverage of a set of polygons, filled with the non-zero rule; `min` is the corner of the raster in the
/// units of the polygons and `scale` is the number of pixels of a unit.
pub(crate) fn coverage(
    polygons: &[Poly],
    min: [f32; 2],
    scale: f32,
    width: usize,
    height: usize,
) -> Vec<f32> {
    const ROWS: usize = 4;
    let mut edges: Vec<(f32, f32, f32, f32, i32)> = Vec::new();
    for polygon in polygons {
        for index in 0..polygon.len() {
            let a = polygon[index];
            let b = polygon[(index + 1) % polygon.len()];
            let (x0, y0, x1, y1) = (
                (a[0] - min[0]) * scale,
                (a[1] - min[1]) * scale,
                (b[0] - min[0]) * scale,
                (b[1] - min[1]) * scale,
            );
            if (y0 - y1).abs() < 1e-6 {
                continue;
            }
            if y0 < y1 {
                edges.push((x0, y0, x1, y1, 1))
            } else {
                edges.push((x1, y1, x0, y0, -1))
            }
        }
    }
    let mut cover = vec![0f32; width * height];
    let mut crossings: Vec<(f32, i32)> = Vec::new();
    for row in 0..height {
        for sub in 0..ROWS {
            let y = row as f32 + (sub as f32 + 0.5) / ROWS as f32;
            crossings.clear();
            for &(x0, y0, x1, y1, direction) in &edges {
                if y0 <= y && y < y1 {
                    crossings.push((x0 + (y - y0) / (y1 - y0) * (x1 - x0), direction));
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for index in 0..crossings.len() {
                winding += crossings[index].1;
                if winding != 0 && index + 1 < crossings.len() {
                    add_span(
                        &mut cover[row * width..(row + 1) * width],
                        crossings[index].0,
                        crossings[index + 1].0,
                        1.0 / ROWS as f32,
                    );
                }
            }
        }
    }
    cover
}

/// Adds `weight` times the covered part of each cell of a row between `x0` and `x1`.
fn add_span(row: &mut [f32], x0: f32, x1: f32, weight: f32) {
    let width = row.len() as f32;
    let (x0, x1) = (x0.clamp(0.0, width), x1.clamp(0.0, width));
    if x1 <= x0 {
        return;
    }
    let first = x0.floor() as usize;
    let last = (x1.ceil() as usize).min(row.len());
    for (index, cell) in row.iter_mut().enumerate().take(last).skip(first) {
        let overlap = (x1.min(index as f32 + 1.0) - x0.max(index as f32)).max(0.0);
        *cell += overlap * weight;
    }
}

/// A texture of `width` x `height` pixels whose colours `pixel` gives.
pub(crate) fn texture(
    context: &Context,
    name: &str,
    width: usize,
    height: usize,
    pixel: impl Fn(usize, usize) -> Color32,
) -> TextureHandle {
    let mut bytes = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let color = pixel(x, y);
            bytes.extend_from_slice(&[color.r(), color.g(), color.b(), color.a()]);
        }
    }
    context.load_texture(
        name,
        ColorImage::from_rgba_premultiplied([width, height], &bytes),
        TextureOptions::LINEAR,
    )
}

/// A colour of the identity premultiplied by a coverage.
pub(crate) fn premultiplied(color: [u8; 3], cover: f32) -> Color32 {
    let a = cover.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (color[0] as f32 * a).round() as u8,
        (color[1] as f32 * a).round() as u8,
        (color[2] as f32 * a).round() as u8,
        (a * 255.0).round() as u8,
    )
}

/// A colour written as `#RRGGBB`; black when the text is not one.
pub(crate) fn hex(text: &str) -> [u8; 3] {
    let value = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0);
    [(value >> 16) as u8, (value >> 8) as u8, value as u8]
}

/// Stops of a gradient: the position from 0 to 1 and the colour.
pub(crate) type Stops = &'static [(f32, [u8; 3])];

/// The silver metal of the identity.
pub(crate) const SILVER_METAL: Stops = &[
    (0.0, [0xF7, 0xF9, 0xFB]),
    (0.16, [0xC3, 0xC9, 0xD1]),
    (0.36, [0xEE, 0xF1, 0xF4]),
    (0.58, [0x9A, 0xA1, 0xAA]),
    (0.8, [0xD8, 0xDC, 0xE2]),
    (1.0, [0x8A, 0x91, 0x9A]),
];

/// The gold metal of the identity.
pub(crate) const GOLD_METAL: Stops = &[
    (0.0, [0xF6, 0xE3, 0xB4]),
    (0.22, [0xD6, 0xAE, 0x66]),
    (0.46, [0xB9, 0x89, 0x3F]),
    (0.7, [0xF0, 0xD6, 0xA0]),
    (1.0, [0xA9, 0x79, 0x2F]),
];

/// Colour of a gradient at `t` from 0 to 1.
fn stop_color(stops: Stops, t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    for pair in stops.windows(2) {
        if t <= pair[1].0 {
            let k = (t - pair[0].0) / (pair[1].0 - pair[0].0).max(1e-6);
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
            return [
                mix(pair[0].1[0], pair[1].1[0]),
                mix(pair[0].1[1], pair[1].1[1]),
                mix(pair[0].1[2], pair[1].1[2]),
            ];
        }
    }
    stops[stops.len() - 1].1
}

/// Colour of the metal gradient at a point of the box of the shape: the gradient of the identity, from
/// (0.05, 0) to (0.95, 1) in the units of the box.
pub(crate) fn metal_at(stops: Stops, u: f32, v: f32) -> [u8; 3] {
    let (dx, dy) = (0.9, 1.0);
    let t = ((u - 0.05) * dx + v * dy) / (dx * dx + dy * dy);
    stop_color(stops, t)
}

/// Source over of two premultiplied colours.
pub(crate) fn blend(below: Color32, above: Color32) -> Color32 {
    let inverse = 255 - above.a() as u32;
    let mix = |b: u8, a: u8| (a as u32 + b as u32 * inverse / 255).min(255) as u8;
    Color32::from_rgba_premultiplied(
        mix(below.r(), above.r()),
        mix(below.g(), above.g()),
        mix(below.b(), above.b()),
        mix(below.a(), above.a()),
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
