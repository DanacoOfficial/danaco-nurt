// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/svg_path.rs
// Responsibility:   Paths of the identity: the paths of an SVG text, parsed and flattened into closed polygons.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing and flattening of SVG paths.
//!
//! Only the absolute commands M, L, H, V, C, Q and Z occur in the files of the identity; curves
//! are flattened into 16 (cubic) or 12 (quadratic) segments.

/// A closed polygon.
pub(crate) type Poly = Vec<[f32; 2]>;

/// The numbers of the arguments of a command, in their order.
fn numbers_of(text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        if matches!(bytes[index], b'-' | b'+') {
            index += 1;
        }
        let mut seen_dot = false;
        let mut digits = 0;
        while index < bytes.len()
            && (bytes[index].is_ascii_digit() || (bytes[index] == b'.' && !seen_dot))
        {
            seen_dot |= bytes[index] == b'.';
            digits += usize::from(bytes[index].is_ascii_digit());
            index += 1;
        }
        if digits > 0 {
            index = after_exponent(bytes, index);
            if let Ok(value) = text[start..index].parse::<f32>() {
                out.push(value);
            }
        } else {
            index = start + 1;
        }
    }
    out
}

/// Index after the exponent of a number that ends at `index`; `index` when there is none.
fn after_exponent(bytes: &[u8], mut index: usize) -> usize {
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        index += 1;
        if index < bytes.len() && matches!(bytes[index], b'-' | b'+') {
            index += 1;
        }
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
    }
    index
}

/// Appends a cubic Bézier curve, flattened into 16 segments, without its first point.
fn cubic(out: &mut Poly, p: [[f32; 2]; 4]) {
    for step in 1..=16 {
        let t = step as f32 / 16.0;
        let u = 1.0 - t;
        let x = u * u * u * p[0][0]
            + 3.0 * u * u * t * p[1][0]
            + 3.0 * u * t * t * p[2][0]
            + t * t * t * p[3][0];
        let y = u * u * u * p[0][1]
            + 3.0 * u * u * t * p[1][1]
            + 3.0 * u * t * t * p[2][1]
            + t * t * t * p[3][1];
        out.push([x, y]);
    }
}

/// Appends a quadratic Bézier curve, flattened into 12 segments, without its first point.
fn quadratic(out: &mut Poly, p: [[f32; 2]; 3]) {
    for step in 1..=12 {
        let t = step as f32 / 12.0;
        let u = 1.0 - t;
        out.push([
            u * u * p[0][0] + 2.0 * u * t * p[1][0] + t * t * p[2][0],
            u * u * p[0][1] + 2.0 * u * t * p[1][1] + t * t * p[2][1],
        ]);
    }
}

/// The polygons of a path while it is parsed: the closed ones, the open one and the pen.
struct Flattener {
    /// Closed polygons.
    polygons: Vec<Poly>,
    /// The polygon being drawn.
    current: Poly,
    /// Position of the pen.
    at: [f32; 2],
}

impl Flattener {
    /// Applies one command with the text of its arguments.
    fn apply(&mut self, command: char, arguments: &str) {
        let n = numbers_of(arguments);
        match command {
            'M' => self.move_to(&n),
            'L' => {
                for pair in n.as_chunks::<2>().0 {
                    self.line_to([pair[0], pair[1]]);
                }
            }
            'H' => {
                for value in &n {
                    self.line_to([*value, self.at[1]]);
                }
            }
            'V' => {
                for value in &n {
                    self.line_to([self.at[0], *value]);
                }
            }
            'C' => {
                for six in n.as_chunks::<6>().0 {
                    let from = self.at;
                    cubic(
                        &mut self.current,
                        [from, [six[0], six[1]], [six[2], six[3]], [six[4], six[5]]],
                    );
                    self.at = [six[4], six[5]];
                }
            }
            'Q' => {
                for four in n.as_chunks::<4>().0 {
                    let from = self.at;
                    quadratic(
                        &mut self.current,
                        [from, [four[0], four[1]], [four[2], four[3]]],
                    );
                    self.at = [four[2], four[3]];
                }
            }
            'Z' | 'z' => self.close(),
            _ => {}
        }
    }

    /// Starts a new polygon at the first point of `n`; an open polygon with an area is kept.
    fn move_to(&mut self, n: &[f32]) {
        if self.current.len() > 2 {
            self.polygons.push(std::mem::take(&mut self.current));
        }
        self.current.clear();
        if n.len() >= 2 {
            self.at = [n[0], n[1]];
            self.current.push(self.at);
        }
    }

    /// Draws a straight segment to `point`.
    fn line_to(&mut self, point: [f32; 2]) {
        self.at = point;
        self.current.push(point);
    }

    /// Closes the polygon being drawn; the pen returns to its first point.
    fn close(&mut self) {
        if self.current.len() > 2 {
            self.at = self.current[0];
            self.polygons.push(std::mem::take(&mut self.current));
        }
        self.current.clear();
    }
}

/// Parses an SVG path of the commands M, L, H, V, C, Q and Z (absolute) into closed polygons.
pub(crate) fn parse_path(d: &str) -> Vec<Poly> {
    let mut path = Flattener {
        polygons: Vec::new(),
        current: Vec::new(),
        at: [0.0, 0.0],
    };
    let mut command = ' ';
    let mut arguments = String::new();
    for character in d.chars() {
        if character.is_ascii_alphabetic() && character != 'e' && character != 'E' {
            path.apply(command, &arguments);
            command = character;
            arguments.clear();
            if character == 'Z' || character == 'z' {
                path.apply('Z', "");
                command = ' ';
            }
        } else {
            arguments.push(character);
        }
    }
    path.apply(command, &arguments);
    if path.current.len() > 2 {
        path.polygons.push(path.current);
    }
    path.polygons
}

/// The `d` of every `<path fill="…" d="…">` of an SVG text, with its fill.
pub(crate) fn paths_of(svg: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find("<path ") {
        let tag_end = rest[start..]
            .find('>')
            .map_or(rest.len(), |end| start + end);
        let tag = &rest[start..tag_end];
        let attribute = |name: &str| {
            let key = format!("{name}=\"");
            tag.find(&key).and_then(|at| {
                let from = at + key.len();
                tag[from..]
                    .find('"')
                    .map(|to| tag[from..from + to].to_string())
            })
        };
        if let (Some(fill), Some(d)) = (attribute("fill"), attribute("d")) {
            out.push((fill, d));
        }
        rest = &rest[tag_end.min(rest.len())..];
        if rest.is_empty() {
            break;
        }
        rest = &rest[1..];
    }
    out
}

/// Box of a set of polygons: the least x and y, then the greatest x and y.
pub(crate) fn bounds(polygons: &[Poly]) -> [f32; 4] {
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for point in polygons.iter().flatten() {
        bounds[0] = bounds[0].min(point[0]);
        bounds[1] = bounds[1].min(point[1]);
        bounds[2] = bounds[2].max(point[0]);
        bounds[3] = bounds[3].max(point[1]);
    }
    bounds
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
