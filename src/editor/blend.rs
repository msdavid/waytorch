//! Text that looks captured rather than drawn: rendered onto its piece of
//! the screenshot the way a screen and a lossy save would have done it,
//! then pasted back as pixels.
//!
//! Only what changed is kept (pixels within a hair of the screenshot stay
//! transparent), so marks under the text mostly survive. They do not take
//! part in the effects: the text is blended against the screenshot alone.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use tiny_skia::{FilterQuality, Pixmap, PixmapMut, PixmapPaint, Transform};

use super::doc::{Object, Shape};
use crate::config::TextLook;

/// A rendered patch and where its top-left corner sits, in image pixels.
type Patch = Rc<(Pixmap, i32, i32)>;

/// The patch for `o`, made once per look and position.
pub fn draw(o: &Object, px: &mut PixmapMut, t: Transform, base: &Pixmap) {
    thread_local! {
        static CACHE: RefCell<HashMap<u64, Option<Patch>>> = RefCell::new(HashMap::new());
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    o.fingerprint(&mut h);
    (base as *const Pixmap as usize, base.width(), base.height()).hash(&mut h);
    let key = h.finish();
    let patch = CACHE.with_borrow_mut(|c| {
        if c.len() > 64 {
            c.clear();
        }
        c.entry(key).or_insert_with(|| patch(o, base).map(Rc::new)).clone()
    });
    let Some(patch) = patch else { return };
    let (img, x, y) = &*patch;
    // Zoomed in, show the pixels as they are: that is the point.
    let quality = if t.sx >= 1.0 { FilterQuality::Nearest } else { FilterQuality::Bilinear };
    let paint = PixmapPaint { quality, ..PixmapPaint::default() };
    px.draw_pixmap(0, 0, img.as_ref(), &paint, t.pre_translate(*x as f32, *y as f32), None);
}

/// JPEG blocks are 8 pixels, colour blocks 16 with 4:2:0 subsampling; the
/// patch keeps to the screenshot's grid so its blocks fall where a saved
/// screenshot's would.
const GRID: i32 = 16;

fn patch(o: &Object, base: &Pixmap) -> Option<(Pixmap, i32, i32)> {
    let Shape::Text { look, .. } = &o.shape else { return None };
    let look = look.clone();
    let mut plain = o.clone();
    if let Shape::Text { pos, look: l, .. } = &mut plain.shape {
        *l = TextLook { font: look.font.clone(), ..TextLook::default() };
        if look.snap {
            // Screens draw text at whole-pixel sizes from whole-pixel origins.
            *pos = (pos.0.round(), pos.1.round());
            plain.size = plain.size.round().max(1.0);
        }
    }
    let margin = 2.0 + look.soft * 3.0;
    let b = plain.bounds().inflate(margin);
    let (mut x0, mut y0) = (b.x.floor() as i32, b.y.floor() as i32);
    let (mut x1, mut y1) = (b.right().ceil() as i32, b.bottom().ceil() as i32);
    if look.noise > 0 {
        x0 = x0.div_euclid(GRID) * GRID;
        y0 = y0.div_euclid(GRID) * GRID;
        x1 = (x1 + GRID - 1).div_euclid(GRID) * GRID;
        y1 = (y1 + GRID - 1).div_euclid(GRID) * GRID;
    }
    let (x0, y0) = (x0.max(0), y0.max(0));
    let (x1, y1) = (x1.min(base.width() as i32), y1.min(base.height() as i32));
    let (w, h) = (u32::try_from(x1 - x0).ok()?, u32::try_from(y1 - y0).ok()?);
    let bg = super::doc::crop_pixmap(base, x0, y0, w, h)?;

    // Fringes need the text at three samples per pixel, one per colour stripe.
    let k = if look.fringe { 3 } else { 1 };
    let mut hi = Pixmap::new(w * k, h)?;
    let stretch = Transform::from_scale(k as f32, 1.0);
    hi.draw_pixmap(0, 0, bg.as_ref(), &PixmapPaint { quality: FilterQuality::Nearest, ..PixmapPaint::default() }, stretch, None);
    plain.render_plain(&mut hi.as_mut(), stretch.pre_translate(-x0 as f32, -y0 as f32), base);
    let mut out = if look.fringe { subpixel(&hi, w, h) } else { hi };
    if look.soft > 0.0 {
        blur(&mut out, look.soft);
    }
    // Which 8×8 blocks the text touched, before compression muddies it.
    let inked = inked_blocks(&out, &bg);
    if look.noise > 0 {
        out = jpeg(&out, look.noise).unwrap_or(out);
    }
    keep_changes(&mut out, &bg, &inked);
    Some((out, x0, y0))
}

/// One pixel from three samples, ClearType-style: red from the left sample,
/// green the middle, blue the right, each softened across its neighbours
/// so the fringes stay faint.
fn subpixel(hi: &Pixmap, w: u32, h: u32) -> Pixmap {
    const TAPS: [u32; 5] = [1, 2, 3, 2, 1];
    let mut out = Pixmap::new(w, h).expect("non-empty");
    let (src, hw) = (hi.data(), (w * 3) as i64);
    let dst = out.data_mut();
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let o = ((y * w as i64 + x) * 4) as usize;
            for c in 0..3 {
                let centre = x * 3 + c as i64;
                let mut acc = 0;
                for (i, wt) in TAPS.iter().enumerate() {
                    let sx = (centre + i as i64 - 2).clamp(0, hw - 1);
                    acc += src[((y * hw + sx) * 4) as usize + c] as u32 * wt;
                }
                dst[o + c] = (acc / 9) as u8;
            }
            let a = src[((y * hw + x * 3 + 1) * 4 + 3) as usize];
            dst[o + 3] = a;
            for c in 0..3 {
                dst[o + c] = dst[o + c].min(a); // stay premultiplied
            }
        }
    }
    out
}

/// Gaussian blur with standard deviation `sigma` pixels, both ways.
fn blur(px: &mut Pixmap, sigma: f64) {
    let r = (sigma * 3.0).ceil() as i64;
    let kernel: Vec<f64> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f64 = kernel.iter().sum();
    let (w, h) = (px.width() as i64, px.height() as i64);
    for horizontal in [true, false] {
        let src = px.data().to_vec();
        let dst = px.data_mut();
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0; 4];
                for (i, k) in kernel.iter().enumerate() {
                    let d = i as i64 - r;
                    let (sx, sy) = if horizontal { ((x + d).clamp(0, w - 1), y) } else { (x, (y + d).clamp(0, h - 1)) };
                    let s = ((sy * w + sx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += src[s + c] as f64 * k;
                    }
                }
                let o = ((y * w + x) * 4) as usize;
                for c in 0..4 {
                    dst[o + c] = (acc[c] / sum).round() as u8;
                }
            }
        }
    }
}

/// Save as a JPEG and read it back: quality falls by 3 a step, from 93 at
/// 1 to 36 at 20, with the usual halved colour resolution.
fn jpeg(px: &Pixmap, strength: u8) -> Option<Pixmap> {
    let (w, h) = (u16::try_from(px.width()).ok()?, u16::try_from(px.height()).ok()?);
    let rgb: Vec<u8> = px
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue()]
        })
        .collect();
    let mut bytes = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut bytes, 96 - strength.min(crate::config::TextLook::NOISE_MAX) * 3);
    enc.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_2_0);
    enc.encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb).ok()?;
    let mut back = crate::import::decode(&bytes).ok()?;
    // JPEG has no alpha: keep the original's.
    for (d, s) in back.pixels_mut().iter_mut().zip(px.pixels()) {
        let c = d.demultiply();
        *d = tiny_skia::ColorU8::from_rgba(c.red(), c.green(), c.blue(), s.alpha()).premultiply();
    }
    Some(back)
}

fn near(o: tiny_skia::PremultipliedColorU8, b: tiny_skia::PremultipliedColorU8) -> bool {
    let n = |x: u8, y: u8| x.abs_diff(y) <= 3;
    n(o.red(), b.red()) && n(o.green(), b.green()) && n(o.blue(), b.blue()) && n(o.alpha(), b.alpha())
}

const BLOCK: u32 = 8;

/// Per 8×8 block (the patch starts on the grid), whether the text changed it.
fn inked_blocks(out: &Pixmap, bg: &Pixmap) -> Vec<bool> {
    let bw = out.width().div_ceil(BLOCK);
    let mut v = vec![false; (bw * out.height().div_ceil(BLOCK)) as usize];
    for (i, (o, b)) in out.pixels().iter().zip(bg.pixels()).enumerate() {
        let (x, y) = (i as u32 % out.width(), i as u32 / out.width());
        if !near(*o, *b) {
            v[((y / BLOCK) * bw + x / BLOCK) as usize] = true;
        }
    }
    v
}

/// Clear every pixel that matches the screenshot to within a hair, and
/// every block the text never touched: a saved screenshot keeps flat areas
/// flat, so compression shifting them would show the patch's outline.
fn keep_changes(out: &mut Pixmap, bg: &Pixmap, inked: &[bool]) {
    let (w, bw) = (out.width(), out.width().div_ceil(BLOCK));
    for (i, (o, b)) in out.pixels_mut().iter_mut().zip(bg.pixels()).enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        if near(*o, *b) || !inked[((y / BLOCK) * bw + x / BLOCK) as usize] {
            *o = tiny_skia::PremultipliedColorU8::TRANSPARENT;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TextLook;

    fn text(look: TextLook) -> Object {
        Object { shape: Shape::Text { pos: (20.3, 20.6), text: "Hello".into(), bubble: None, look }, color: tiny_skia::Color::from_rgba8(20, 20, 20, 255), size: 18.0, angle: 0.0 }
    }

    fn base() -> Pixmap {
        let mut b = Pixmap::new(160, 80).unwrap();
        b.fill(tiny_skia::Color::from_rgba8(240, 240, 240, 255));
        b
    }

    fn render(look: TextLook) -> Pixmap {
        let b = base();
        let mut out = b.clone();
        text(look).render(&mut out.as_mut(), Transform::identity(), &b);
        out
    }

    fn coloured(px: &Pixmap) -> usize {
        px.pixels().iter().filter(|p| p.red().abs_diff(p.blue()) > 12).count()
    }

    #[test]
    fn each_effect_changes_the_text_and_only_fringes_add_colour() {
        let plain = render(TextLook::default());
        assert_eq!(coloured(&plain), 0, "grey on grey");
        for look in [
            TextLook { snap: true, ..TextLook::default() },
            TextLook { soft: 1.0, ..TextLook::default() },
            TextLook { noise: 8, ..TextLook::default() },
            TextLook { fringe: true, ..TextLook::default() },
        ] {
            let out = render(look.clone());
            assert_ne!(out.data(), plain.data(), "{look:?} changed nothing");
            assert_eq!(coloured(&out) > 0, look.fringe, "{look:?}");
        }
    }

    #[test]
    fn blur_spreads_ink_and_jpeg_keeps_the_size() {
        let sharp = render(TextLook::default());
        let soft = render(TextLook { soft: 2.0, ..TextLook::default() });
        let inked = |p: &Pixmap| p.pixels().iter().filter(|c| c.red() < 230).count();
        assert!(inked(&soft) > inked(&sharp));
        let mut px = Pixmap::new(37, 21).unwrap();
        px.fill(tiny_skia::Color::from_rgba8(10, 200, 30, 255));
        let back = jpeg(&px, 5).unwrap();
        assert_eq!((back.width(), back.height()), (37, 21));
    }
}
