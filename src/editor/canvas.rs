//! The canvas: the screenshot, cut down or grown by the crop. Where the crop
//! reaches past the screenshot, each new area takes the colour that most of
//! the screenshot's edge beside it has (or stays transparent), and marks
//! show only on the canvas, as they will in the copy.

use std::collections::HashMap;

use tiny_skia::{Color, FilterQuality, Paint, Pattern, Pixmap, PixmapMut, SpreadMode, Transform};

use crate::geom::Rect;

/// How deep into the screenshot the edge colour is read, in image pixels.
const STRIP: u32 = 10;

/// The place of the screenshot itself in the 3×3 grid of [`Edges`].
const CENTRE: usize = 4;

/// The colours around a screenshot, in a 3×3 grid read row by row: the
/// top-left corner, the top, the top-right corner, the left, (the
/// screenshot itself, unused), and so on.
#[derive(Clone, Copy, Debug)]
pub struct Edges([Color; 9]);

impl Edges {
    /// Each side: the most common colour of its 10 px strip; each corner: of
    /// its 10×10 px corner.
    pub fn of(base: &Pixmap) -> Edges {
        let (w, h) = (base.width(), base.height());
        let (sx, sy) = (STRIP.min(w), STRIP.min(h));
        let cols = [(0, sx), (0, w), (w - sx, w)];
        let rows = [(0, sy), (0, h), (h - sy, h)];
        let mut out = [Color::TRANSPARENT; 9];
        for (j, &ys) in rows.iter().enumerate() {
            for (i, &xs) in cols.iter().enumerate() {
                if j * 3 + i != CENTRE {
                    out[j * 3 + i] = dominant(base, xs, ys);
                }
            }
        }
        Edges(out)
    }
}

/// The most common colour in columns `xs` and rows `ys` (end exclusive).
/// Near colours count as one, so JPEG noise or a faint gradient does not
/// split a background into a thousand colours; the result is their average.
fn dominant(base: &Pixmap, xs: (u32, u32), ys: (u32, u32)) -> Color {
    let mut groups: HashMap<u16, (u32, [u32; 4])> = HashMap::new();
    let px = base.pixels();
    for y in ys.0..ys.1 {
        for x in xs.0..xs.1 {
            let c = px[(y * base.width() + x) as usize].demultiply();
            let rgba = [c.red(), c.green(), c.blue(), c.alpha()];
            let key = rgba.iter().fold(0u16, |k, &v| k << 4 | (v >> 4) as u16);
            let g = groups.entry(key).or_default();
            g.0 += 1;
            for (sum, v) in g.1.iter_mut().zip(rgba) {
                *sum += v as u32;
            }
        }
    }
    let Some((_, (n, sum))) = groups.into_iter().max_by_key(|&(key, (n, _))| (n, key)) else { return Color::TRANSPARENT };
    let [r, g, b, a] = sum.map(|s| (s / n) as u8);
    Color::from_rgba8(r, g, b, a)
}

/// The parts of `canvas` outside the screenshot `img`, each with its place
/// in the 3×3 grid of [`Edges`].
fn margins(canvas: Rect, img: Rect) -> impl Iterator<Item = (usize, Rect)> {
    let span = |lo: f64, hi: f64, a: f64, b: f64| {
        let (a, b) = (a.clamp(lo, hi), b.clamp(lo, hi));
        [(lo, a), (a, b), (b, hi)]
    };
    let xs = span(canvas.x, canvas.right(), img.x, img.right());
    let ys = span(canvas.y, canvas.bottom(), img.y, img.bottom());
    (0..9).filter(|&k| k != CENTRE).filter_map(move |k| {
        let ((x0, x1), (y0, y1)) = (xs[k % 3], ys[k / 3]);
        (x1 > x0 && y1 > y0).then(|| (k, Rect::new(x0, y0, x1 - x0, y1 - y0)))
    })
}

/// True if `canvas` reaches past the screenshot `img` somewhere.
pub fn grown(canvas: Rect, img: Rect) -> bool {
    margins(canvas, img).next().is_some()
}

/// Fill the parts of `canvas` outside `img` with the edge colours.
pub fn paint_edges(px: &mut PixmapMut, canvas: Rect, img: Rect, edges: &Edges, t: Transform) {
    for (k, r) in margins(canvas, img) {
        if let Some(r) = r.to_skia() {
            let mut paint = Paint { anti_alias: false, ..Paint::default() };
            paint.set_color(edges.0[k]);
            px.fill_rect(r, &paint, t, None);
        }
    }
}

/// The editor's sign for "transparent here": a grey checkerboard over the
/// parts of `canvas` outside `img`, in fixed screen-sized squares.
pub fn paint_checker(px: &mut PixmapMut, canvas: Rect, img: Rect, t: Transform) {
    const SQ: u32 = 8;
    let Some(mut tile) = Pixmap::new(SQ * 2, SQ * 2) else { return };
    tile.fill(Color::from_rgba8(204, 204, 204, 255));
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(153, 153, 153, 255));
    for xy in [0.0, SQ as f32] {
        if let Some(r) = tiny_skia::Rect::from_xywh(xy, xy, SQ as f32, SQ as f32) {
            tile.fill_rect(r, &paint, Transform::identity(), None);
        }
    }
    // The pattern lives in screen pixels, whatever the zoom.
    let shader = Pattern::new(tile.as_ref(), SpreadMode::Repeat, FilterQuality::Nearest, 1.0, t.invert().unwrap_or_default());
    let paint = Paint { shader, anti_alias: false, ..Paint::default() };
    for (_, r) in margins(canvas, img) {
        if let Some(r) = r.to_skia() {
            px.fill_rect(r, &paint, t, None);
        }
    }
}

/// Put `from`'s pixels back everywhere outside the rectangles `keep`
/// (device pixels, `[x0, y0, x1, y1)`): marks past the canvas disappear.
pub fn restore_outside(px: &mut PixmapMut, from: &Pixmap, keep: &[[i32; 4]]) {
    let (w, h) = (px.width() as i32, px.height() as i32);
    let src = from.data();
    let dst = px.data_mut();
    let mut spans: Vec<(i32, i32)> = Vec::with_capacity(keep.len());
    for y in 0..h {
        spans.clear();
        spans.extend(keep.iter().filter(|k| k[1] <= y && y < k[3]).map(|k| (k[0].clamp(0, w), k[2].clamp(0, w))));
        spans.sort_unstable();
        let mut x = 0;
        let row = (y * w * 4) as usize;
        let mut copy = |a: i32, b: i32| {
            if b > a {
                let (a, b) = (row + a as usize * 4, row + b as usize * 4);
                dst[a..b].copy_from_slice(&src[a..b]);
            }
        };
        for &(a, b) in &spans {
            copy(x, a);
            x = x.max(b);
        }
        copy(x, w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: Color) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        p.fill(c);
        p
    }

    fn rgb(c: Color) -> [u8; 3] {
        let c = c.to_color_u8();
        [c.red(), c.green(), c.blue()]
    }

    #[test]
    fn the_background_wins_over_text_in_the_strip() {
        let blue = Color::from_rgba8(150, 200, 240, 255);
        let mut base = solid(100, 60, blue);
        // White "text" in the top strip, a third of it.
        let mut white = Paint::default();
        white.set_color(Color::WHITE);
        base.fill_rect(tiny_skia::Rect::from_xywh(20.0, 2.0, 33.0, 6.0).unwrap(), &white, Transform::identity(), None);
        // A slightly different blue (noise) still counts as the background.
        base.fill_rect(
            tiny_skia::Rect::from_xywh(60.0, 0.0, 10.0, 10.0).unwrap(),
            &{
                let mut p = Paint::default();
                p.set_color(Color::from_rgba8(152, 201, 238, 255));
                p
            },
            Transform::identity(),
            None,
        );
        let e = Edges::of(&base);
        let top = rgb(e.0[1]);
        assert!(top.iter().zip([150, 200, 240]).all(|(&a, b): (&u8, i32)| (a as i32 - b).abs() <= 2), "top is {top:?}");
    }

    #[test]
    fn each_side_and_corner_reads_its_own_edge() {
        let mut base = solid(100, 60, Color::from_rgba8(10, 10, 10, 255));
        let mut red = Paint::default();
        red.set_color(Color::from_rgba8(255, 0, 0, 255));
        base.fill_rect(tiny_skia::Rect::from_xywh(0.0, 40.0, 100.0, 20.0).unwrap(), &red, Transform::identity(), None);
        let e = Edges::of(&base);
        assert_eq!(rgb(e.0[1]), [10, 10, 10], "top");
        assert_eq!(rgb(e.0[7]), [255, 0, 0], "bottom");
        assert_eq!(rgb(e.0[6]), [255, 0, 0], "bottom-left corner");
        assert_eq!(rgb(e.0[3]), [10, 10, 10], "left: most of its strip is dark");
    }

    #[test]
    fn margins_cover_only_the_canvas_outside_the_screenshot() {
        let img = Rect::new(0.0, 0.0, 100.0, 60.0);
        // Grown 20 px to the left, cut 10 px at the top.
        let m: Vec<_> = margins(Rect::new(-20.0, 10.0, 120.0, 50.0), img).collect();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].0, 3, "only the left side");
        assert_eq!((m[0].1.x, m[0].1.y, m[0].1.w, m[0].1.h), (-20.0, 10.0, 20.0, 50.0));
        assert_eq!(margins(img, img).count(), 0, "no crop past the edge, no margins");
    }

    #[test]
    fn restore_keeps_only_the_listed_rectangles() {
        let from = solid(10, 4, Color::BLACK);
        let mut out = solid(10, 4, Color::WHITE);
        restore_outside(&mut out.as_mut(), &from, &[[2, 1, 5, 3], [4, 1, 7, 2]]);
        let white = |x: u32, y: u32| out.pixel(x, y).unwrap().red() == 255;
        assert!(white(2, 1) && white(6, 1) && white(4, 2));
        assert!(!white(1, 1) && !white(7, 1) && !white(5, 2) && !white(3, 0) && !white(3, 3));
    }
}
