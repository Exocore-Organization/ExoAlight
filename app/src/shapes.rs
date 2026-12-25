//! The tray, stage, hit test and SVG use the same normalized contours.
use eframe::egui::{self, Color32, Pos2, Vec2};

pub const PAGES: &[&[&str]] = &[
    &[
        "Circle",
        "Rounded Rect",
        "Cross",
        "Arc",
        "Triangle",
        "Pie",
        "Hexagon",
        "Multifoil",
        "Arrow",
        "Quad",
        "Rectangle",
        "Star",
        "Line",
        "Wide Line",
        "Pentagon",
    ],
    &[
        "Callout",
        "Teardrop",
        "Snowflake",
        "Shield",
        "Check Mark",
        "Moon",
        "Cloud",
        "Play",
        "Spiral",
        "Sparkle",
        "Stamp",
        "Heart",
        "Lightning",
        "Puzzle",
        "Pin",
    ],
    &[
        "Flag",
        "Thumb",
        "Paper Plane",
        "House",
        "Leaf",
        "Bookmark",
        "Pointer",
        "Flame",
        "Umbrella",
        "Laurel",
        "Diamond",
        "Airplane",
        "Banner",
        "Ribbon",
        "Bomb",
    ],
    &[
        "Sailboat", "Search", "Key", "Sun", "Man", "Rocket", "Envelope", "Woman", "Car",
    ],
];

pub fn contour(name: &str, size: Vec2) -> Option<Vec<Pos2>> {
    let xy = |x: f32, y: f32| Pos2::new(x * size.x, y * size.y);
    let radial = |points: usize, lobes: usize, inner: f32| {
        (0..points)
            .map(|i| {
                let t = i as f32 * std::f32::consts::TAU / points as f32;
                let r = 0.5 * (inner + (1. - inner) * (0.5 + 0.5 * (t * lobes as f32).cos()));
                xy(t.sin() * r, -t.cos() * r)
            })
            .collect()
    };
    match name {
        "Multifoil" => return Some(radial(80, 5, 0.54)),
        "Sparkle" => return Some(radial(8, 4, 0.33)),
        "Sun" => return Some(radial(32, 16, 0.56)),
        "Snowflake" => return Some(radial(24, 12, 0.26)),
        "Heart" => {
            return Some(
                (0..64)
                    .map(|i| {
                        let t = i as f32 * std::f32::consts::TAU / 64.;
                        xy(
                            t.sin().powi(3) * 0.5,
                            (-13. * t.cos()
                                + 5. * (2. * t).cos()
                                + 2. * (3. * t).cos()
                                + (4. * t).cos()
                                - 2.)
                                / 32.,
                        )
                    })
                    .collect(),
            )
        }
        "Arc" | "Moon" | "Spiral" => {
            let mut v = Vec::new();
            for i in (0..64).chain((0..64).rev()) {
                let t = i as f32 / 63.;
                let inner = v.len() >= 64;
                let (a, r) = match name {
                    "Spiral" => (t * 16., 0.04 + t * 0.46 - if inner { 0.065 } else { 0. }),
                    "Moon" => (
                        1.1 + t * 4.08,
                        0.5 - if inner {
                            0.33 * (t * std::f32::consts::PI).sin()
                        } else {
                            0.
                        },
                    ),
                    _ => (t * 4.95, if inner { 0.37 } else { 0.5 }),
                };
                v.push(xy(r * a.cos(), r * a.sin()));
            }
            return Some(v);
        }
        "Stamp" => {
            let mut v = Vec::new();
            for i in 0..4 {
                for j in 0..13 {
                    let a = j as f32 / 13. - 0.5;
                    let b = if j % 2 == 0 { -0.5 } else { -0.43 };
                    v.push(match i {
                        0 => xy(a, b),
                        1 => xy(-b, a),
                        2 => xy(-a, -b),
                        _ => xy(b, -a),
                    });
                }
            }
            return Some(v);
        }
        _ => {}
    }
    // Coordinates are on a 20-unit square, clockwise around the silhouette.
    let points: &[(i8, i8)] = match name {
        "Quad" => &[(0, 0), (15, 0), (20, 20), (0, 20)],
        "Line" => &[(0, 19), (19, 0), (20, 1), (1, 20)],
        "Wide Line" => &[(0, 16), (16, 0), (20, 4), (4, 20)],
        "Pentagon" => &[(0, 0), (9, 0), (9, 9), (20, 20), (0, 20)],
        "Callout" => &[
            (1, 1),
            (19, 1),
            (20, 2),
            (20, 15),
            (19, 16),
            (7, 16),
            (4, 20),
            (4, 16),
            (0, 16),
            (0, 2),
        ],
        "Teardrop" => &[
            (10, 0),
            (17, 11),
            (17, 15),
            (15, 18),
            (12, 20),
            (8, 20),
            (5, 18),
            (3, 15),
            (3, 11),
        ],
        "Shield" => &[
            (0, 2),
            (10, 0),
            (20, 2),
            (18, 12),
            (15, 17),
            (10, 20),
            (5, 17),
            (2, 12),
        ],
        "Check Mark" => &[(0, 11), (3, 8), (8, 13), (17, 3), (20, 6), (8, 19)],
        "Cloud" => &[
            (0, 13),
            (2, 10),
            (4, 10),
            (6, 6),
            (10, 4),
            (14, 5),
            (16, 9),
            (19, 10),
            (20, 13),
            (19, 16),
            (1, 16),
        ],
        "Play" => &[(2, 0), (20, 10), (2, 20)],
        "Lightning" => &[(9, 0), (19, 0), (11, 8), (17, 8), (2, 20), (7, 11), (2, 11)],
        "Puzzle" => &[
            (1, 2),
            (7, 2),
            (7, 0),
            (12, 0),
            (12, 2),
            (18, 2),
            (18, 7),
            (20, 7),
            (20, 12),
            (18, 12),
            (18, 19),
            (12, 19),
            (12, 16),
            (7, 16),
            (7, 19),
            (1, 19),
            (1, 12),
            (4, 12),
            (4, 7),
            (1, 7),
        ],
        "Pin" => &[
            (0, 6),
            (7, 0),
            (8, 3),
            (14, 7),
            (17, 7),
            (12, 12),
            (20, 20),
            (10, 14),
            (7, 17),
            (7, 13),
            (4, 7),
        ],
        "Flag" => &[
            (1, 0),
            (10, 2),
            (19, 1),
            (19, 12),
            (10, 13),
            (3, 11),
            (3, 20),
            (1, 20),
        ],
        "Thumb" => &[
            (0, 9),
            (6, 9),
            (10, 4),
            (11, 0),
            (14, 1),
            (14, 7),
            (20, 7),
            (18, 19),
            (0, 19),
        ],
        "Paper Plane" => &[
            (0, 8),
            (20, 1),
            (14, 19),
            (9, 14),
            (6, 18),
            (6, 12),
            (16, 5),
            (5, 11),
        ],
        "House" => &[
            (0, 9),
            (10, 0),
            (20, 9),
            (17, 9),
            (17, 19),
            (12, 19),
            (12, 13),
            (8, 13),
            (8, 19),
            (3, 19),
            (3, 9),
        ],
        "Leaf" => &[
            (17, 0),
            (17, 8),
            (15, 13),
            (11, 16),
            (6, 16),
            (3, 20),
            (2, 19),
            (6, 14),
            (6, 8),
            (10, 4),
        ],
        "Bookmark" => &[(4, 0), (16, 0), (16, 20), (10, 15), (4, 20)],
        "Pointer" => &[
            (0, 6),
            (6, 6),
            (9, 4),
            (20, 4),
            (20, 7),
            (14, 7),
            (13, 15),
            (6, 16),
            (0, 15),
        ],
        "Flame" => &[
            (9, 0),
            (15, 8),
            (17, 5),
            (19, 13),
            (16, 18),
            (11, 20),
            (13, 15),
            (9, 11),
            (7, 16),
            (9, 20),
            (3, 17),
            (1, 11),
            (4, 6),
            (5, 10),
            (9, 5),
        ],
        "Umbrella" => &[
            (0, 10),
            (2, 5),
            (7, 2),
            (10, 0),
            (13, 2),
            (18, 5),
            (20, 10),
            (15, 9),
            (11, 10),
            (11, 18),
            (8, 20),
            (5, 18),
            (6, 16),
            (8, 18),
            (9, 17),
            (9, 10),
            (5, 9),
        ],
        "Laurel" => &[
            (0, 2),
            (4, 5),
            (3, 7),
            (7, 11),
            (5, 11),
            (10, 17),
            (15, 11),
            (13, 11),
            (17, 7),
            (16, 5),
            (20, 2),
            (19, 10),
            (15, 15),
            (10, 19),
            (5, 15),
            (1, 10),
        ],
        "Airplane" => &[
            (9, 1),
            (10, 0),
            (11, 1),
            (12, 7),
            (20, 12),
            (20, 14),
            (12, 11),
            (11, 17),
            (14, 19),
            (14, 20),
            (10, 19),
            (6, 20),
            (6, 19),
            (9, 17),
            (8, 11),
            (0, 14),
            (0, 12),
            (8, 7),
        ],
        "Banner" => &[
            (0, 7),
            (10, 9),
            (20, 7),
            (19, 10),
            (20, 13),
            (10, 15),
            (0, 13),
            (1, 10),
        ],
        "Ribbon" => &[
            (0, 6),
            (5, 7),
            (5, 5),
            (15, 5),
            (15, 7),
            (20, 6),
            (18, 10),
            (20, 14),
            (15, 14),
            (15, 12),
            (5, 12),
            (5, 14),
            (0, 14),
            (2, 10),
        ],
        "Bomb" => &[
            (6, 5),
            (7, 2),
            (11, 2),
            (12, 0),
            (18, 2),
            (18, 5),
            (16, 5),
            (16, 3),
            (13, 2),
            (12, 5),
            (17, 8),
            (18, 14),
            (14, 19),
            (7, 20),
            (2, 15),
            (2, 9),
        ],
        "Sailboat" => &[
            (0, 15),
            (20, 15),
            (16, 19),
            (4, 19),
            (0, 16),
            (9, 15),
            (9, 1),
            (2, 13),
            (8, 13),
            (10, 0),
            (18, 13),
            (10, 13),
            (10, 15),
        ],
        "Search" => &[
            (0, 6),
            (2, 2),
            (7, 0),
            (12, 2),
            (14, 7),
            (13, 11),
            (20, 18),
            (18, 20),
            (11, 13),
            (6, 14),
            (2, 12),
            (0, 7),
            (3, 7),
            (5, 10),
            (9, 10),
            (11, 7),
            (9, 4),
            (5, 4),
            (3, 6),
        ],
        "Key" => &[
            (0, 8),
            (3, 5),
            (8, 5),
            (11, 8),
            (20, 8),
            (20, 13),
            (18, 13),
            (18, 11),
            (16, 11),
            (16, 13),
            (14, 13),
            (14, 11),
            (11, 11),
            (8, 15),
            (3, 15),
            (0, 12),
        ],
        "Man" | "Woman" => {
            let hem = if name == "Woman" { 4 } else { 7 };
            &[
                (8, 1),
                (10, 0),
                (12, 1),
                (12, 4),
                (11, 5),
                (14, 6),
                (16, 12),
                (14, 12),
                (13, 9),
                (20 - hem, 14),
                (13, 14),
                (13, 20),
                (11, 20),
                (10, 14),
                (9, 20),
                (7, 20),
                (7, 14),
                (hem, 14),
                (7, 9),
                (6, 12),
                (4, 12),
                (6, 6),
                (9, 5),
                (8, 4),
            ]
        }
        "Rocket" => &[
            (10, 0),
            (14, 5),
            (15, 12),
            (18, 19),
            (13, 17),
            (10, 20),
            (7, 17),
            (2, 19),
            (5, 12),
            (6, 5),
        ],
        "Envelope" => &[
            (0, 4),
            (10, 12),
            (20, 4),
            (20, 17),
            (0, 17),
            (0, 3),
            (20, 3),
            (10, 10),
        ],
        "Car" => &[
            (0, 10),
            (3, 4),
            (17, 4),
            (20, 10),
            (20, 18),
            (17, 18),
            (17, 16),
            (3, 16),
            (3, 18),
            (0, 18),
            (0, 9),
            (16, 9),
            (15, 6),
            (5, 6),
            (4, 9),
        ],
        _ => return None,
    };
    Some(
        points
            .iter()
            .map(|&(x, y)| xy(x as f32 / 20. - 0.5, y as f32 / 20. - 0.5))
            .collect(),
    )
}

// Cut every contour at the same heights. Pairing intersections across
// contours implements the same even-odd fill rule used for SVG and picking.
pub fn strips<'a>(paths: impl IntoIterator<Item = &'a [Pos2]>, mut emit: impl FnMut([Pos2; 4])) {
    let mut levels = Vec::new();
    let mut segments = Vec::new();
    for points in paths {
        if points.len() < 3 {
            continue;
        }
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            levels.push(a.y);
            if a.y != b.y {
                segments.push(if a.y < b.y { (a, b) } else { (b, a) });
            }
        }
    }
    levels.sort_by(f32::total_cmp);
    levels.dedup();
    let mut edges = Vec::new();
    for pair in levels.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        edges.clear();
        for &(a, b) in &segments {
            if a.y <= lo && b.y >= hi {
                let x = |y| a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y));
                edges.push((x(lo), x(hi)));
            }
        }
        edges.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        for sides in edges.chunks_exact(2) {
            emit([
                Pos2::new(sides[0].0, lo),
                Pos2::new(sides[1].0, lo),
                Pos2::new(sides[1].1, hi),
                Pos2::new(sides[0].1, hi),
            ]);
        }
    }
}
pub fn paint(p: &egui::Painter, points: &[Pos2], color: Color32) {
    let mut mesh = egui::Mesh::default();
    strips([points], |quad| {
        let i = mesh.vertices.len() as u32;
        for pt in quad {
            mesh.colored_vertex(pt, color);
        }
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    });
    p.add(egui::Shape::mesh(mesh));
}
