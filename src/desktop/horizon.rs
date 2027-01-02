use super::*;

// Draw at the current window scale without decoding or caching a background bitmap.
pub(super) fn paint(ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let rgb = Color32::from_rgb;
    let sky = rgb(23, 31, 40);
    p.rect_filled(r, 16., sky);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let mut mesh = Mesh::default();
    for (y, c) in [
        (0., rgb(31, 43, 72)),
        (0.39, rgb(59, 130, 142)),
        (0.68, rgb(208, 242, 166)),
        (1., sky),
    ] {
        mesh.colored_vertex(at(0.34, y), sky);
        mesh.colored_vertex(at(1., y), c);
    }
    for i in [0, 2, 4] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 2, i + 3);
    }
    p.add(mesh);
    let moon = at(0.787, 0.42);
    for i in 1..13 {
        p.circle_filled(
            moon,
            43. + i as f32 * 6.,
            Color32::from_rgba_premultiplied(4, 8, 6, 9),
        );
    }
    p.circle_filled(moon, 43., rgb(228, 255, 195));
    for i in 1..86 {
        let star = at(
            0.37 + (i * 137 % 599) as f32 / 1000.,
            0.035 + (i * i * 73 % 443) as f32 / 1000.,
        );
        p.circle_filled(
            star,
            if i % 9 == 0 { 1.35 } else { 0.7 },
            Color32::from_white_alpha(135),
        );
    }
    for (x, y) in [(0.57, 0.29), (0.91, 0.16)] {
        p.line_segment(
            [at(x, y), at(x + 0.07, y - 0.09)],
            Stroke::new(1_f32, Color32::from_white_alpha(114)),
        );
        p.circle_filled(at(x, y), 1.6, LIGHT);
    }
    let poly = |v: Vec<Pos2>, c| {
        p.add(Shape::convex_polygon(v, c, Stroke::NONE));
    };
    for (layer, heights, color) in [
        (
            0,
            [66, 61, 49, 57, 38, 53, 64, 59, 48, 54, 34, 46, 53],
            rgb(54, 107, 117),
        ),
        (
            1,
            [55, 48, 55, 43, 58, 65, 68, 76, 64, 68, 56, 52, 40],
            rgb(31, 69, 83),
        ),
        (
            2,
            [66, 58, 68, 60, 69, 72, 81, 87, 82, 75, 72, 63, 59],
            rgb(22, 46, 57),
        ),
        (
            3,
            [74, 71, 77, 80, 83, 91, 92, 98, 94, 90, 81, 79, 71],
            rgb(14, 27, 36),
        ),
    ] {
        let point = |i: usize| at(0.34 + i as f32 * 0.055, heights[i] as f32 * 0.01);
        for i in 0..12 {
            let a = point(i);
            let b = point(i + 1);
            poly(
                vec![a, b, pos2(b.x + 1., r.bottom()), pos2(a.x - 1., r.bottom())],
                color,
            );
            if layer < 2 && a.y > b.y {
                poly(
                    vec![a, b, b + vec2(-8., 21.), a + vec2(4., 8.)],
                    Color32::from_rgba_premultiplied(9, 17, 18, 24),
                );
            }
            if layer >= 2 {
                for j in 0..7 {
                    let root = a.lerp(b, j as f32 / 7.) + vec2(0., 3.);
                    let h = (9 + (i * 43 + j * 29) % 16) as f32 * (layer as f32 - 1.);
                    for k in 0..3 {
                        let base = root - vec2(0., h * k as f32 * 0.2);
                        let span = vec2(h * (0.23 - k as f32 * 0.045), 0.);
                        poly(
                            vec![base - span, base - vec2(0., h * 0.6), base + span],
                            color,
                        );
                    }
                }
            }
        }
    }
    let mut fade = Mesh::default();
    for (x, c) in [(0.33, sky), (0.46, sky), (0.69, Color32::TRANSPARENT)] {
        fade.colored_vertex(at(x, 0.), c);
        fade.colored_vertex(at(x, 1.), c);
    }
    for i in [0, 2] {
        fade.add_triangle(i, i + 1, i + 2);
        fade.add_triangle(i + 1, i + 2, i + 3);
    }
    p.add(fade);
    p.rect_stroke(
        r.expand(8.),
        24.,
        Stroke::new(16_f32, INK),
        StrokeKind::Middle,
    );
}
