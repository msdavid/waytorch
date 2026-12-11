//! Bundled emoji, drawn as vectors so they stay sharp at any size, and the
//! grid the toolbar opens to choose one.
//!
//! Source: Noto Color Emoji drawings (SVG; Apache-2.0, see assets/emoji/LICENSE).

/// (the emoji itself, a short English name for tooltips, SVG source)
pub const EMOJI: &[(&str, &str, &[u8])] = &[
    ("✅", "check mark", include_bytes!("../../assets/emoji/2705.svg")),
    ("❌", "cross mark", include_bytes!("../../assets/emoji/274c.svg")),
    ("✔️", "check mark symbol", include_bytes!("../../assets/emoji/2714.svg")),
    ("✖️", "multiply", include_bytes!("../../assets/emoji/2716.svg")),
    ("⚠️", "warning", include_bytes!("../../assets/emoji/26a0.svg")),
    ("❓", "question mark", include_bytes!("../../assets/emoji/2753.svg")),
    ("❗", "exclamation mark", include_bytes!("../../assets/emoji/2757.svg")),
    ("⭕", "hollow circle", include_bytes!("../../assets/emoji/2b55.svg")),
    ("🚫", "prohibited", include_bytes!("../../assets/emoji/1f6ab.svg")),
    ("⛔", "no entry", include_bytes!("../../assets/emoji/26d4.svg")),
    ("🛑", "stop sign", include_bytes!("../../assets/emoji/1f6d1.svg")),
    ("🚧", "construction", include_bytes!("../../assets/emoji/1f6a7.svg")),
    ("➕", "plus", include_bytes!("../../assets/emoji/2795.svg")),
    ("➖", "minus", include_bytes!("../../assets/emoji/2796.svg")),
    ("💯", "hundred points", include_bytes!("../../assets/emoji/1f4af.svg")),
    ("🆗", "ok button", include_bytes!("../../assets/emoji/1f197.svg")),
    ("🆕", "new button", include_bytes!("../../assets/emoji/1f195.svg")),
    ("🔴", "red circle", include_bytes!("../../assets/emoji/1f534.svg")),
    ("🟠", "orange circle", include_bytes!("../../assets/emoji/1f7e0.svg")),
    ("🟡", "yellow circle", include_bytes!("../../assets/emoji/1f7e1.svg")),
    ("🟢", "green circle", include_bytes!("../../assets/emoji/1f7e2.svg")),
    ("🔵", "blue circle", include_bytes!("../../assets/emoji/1f535.svg")),
    ("⭐", "star", include_bytes!("../../assets/emoji/2b50.svg")),
    ("✨", "sparkles", include_bytes!("../../assets/emoji/2728.svg")),
    ("👉", "point right", include_bytes!("../../assets/emoji/1f449.svg")),
    ("👈", "point left", include_bytes!("../../assets/emoji/1f448.svg")),
    ("👆", "point up", include_bytes!("../../assets/emoji/1f446.svg")),
    ("👇", "point down", include_bytes!("../../assets/emoji/1f447.svg")),
    ("⬆️", "up arrow", include_bytes!("../../assets/emoji/2b06.svg")),
    ("⬇️", "down arrow", include_bytes!("../../assets/emoji/2b07.svg")),
    ("⬅️", "left arrow", include_bytes!("../../assets/emoji/2b05.svg")),
    ("➡️", "right arrow", include_bytes!("../../assets/emoji/27a1.svg")),
    ("↩️", "return arrow", include_bytes!("../../assets/emoji/21a9.svg")),
    ("👍", "thumbs up", include_bytes!("../../assets/emoji/1f44d.svg")),
    ("👎", "thumbs down", include_bytes!("../../assets/emoji/1f44e.svg")),
    ("👏", "clapping hands", include_bytes!("../../assets/emoji/1f44f.svg")),
    ("🙌", "raised hands", include_bytes!("../../assets/emoji/1f64c.svg")),
    ("🙏", "folded hands", include_bytes!("../../assets/emoji/1f64f.svg")),
    ("✋", "raised hand", include_bytes!("../../assets/emoji/270b.svg")),
    ("👀", "eyes", include_bytes!("../../assets/emoji/1f440.svg")),
    ("💪", "flexed biceps", include_bytes!("../../assets/emoji/1f4aa.svg")),
    ("🤝", "handshake", include_bytes!("../../assets/emoji/1f91d.svg")),
    ("🔥", "fire", include_bytes!("../../assets/emoji/1f525.svg")),
    ("💡", "light bulb", include_bytes!("../../assets/emoji/1f4a1.svg")),
    ("🐛", "bug", include_bytes!("../../assets/emoji/1f41b.svg")),
    ("🔒", "locked", include_bytes!("../../assets/emoji/1f512.svg")),
    ("🔓", "unlocked", include_bytes!("../../assets/emoji/1f513.svg")),
    ("🔑", "key", include_bytes!("../../assets/emoji/1f511.svg")),
    ("🔍", "magnifier", include_bytes!("../../assets/emoji/1f50d.svg")),
    ("📌", "pushpin", include_bytes!("../../assets/emoji/1f4cc.svg")),
    ("📍", "location pin", include_bytes!("../../assets/emoji/1f4cd.svg")),
    ("🎯", "bullseye", include_bytes!("../../assets/emoji/1f3af.svg")),
    ("🚀", "rocket", include_bytes!("../../assets/emoji/1f680.svg")),
    ("🎉", "party popper", include_bytes!("../../assets/emoji/1f389.svg")),
    ("🏁", "chequered flag", include_bytes!("../../assets/emoji/1f3c1.svg")),
    ("⏰", "alarm clock", include_bytes!("../../assets/emoji/23f0.svg")),
    ("⏳", "hourglass", include_bytes!("../../assets/emoji/23f3.svg")),
    ("📎", "paperclip", include_bytes!("../../assets/emoji/1f4ce.svg")),
    ("📝", "memo", include_bytes!("../../assets/emoji/1f4dd.svg")),
    ("📷", "camera", include_bytes!("../../assets/emoji/1f4f7.svg")),
    ("💬", "speech bubble", include_bytes!("../../assets/emoji/1f4ac.svg")),
    ("💭", "thought bubble", include_bytes!("../../assets/emoji/1f4ad.svg")),
    ("🔔", "bell", include_bytes!("../../assets/emoji/1f514.svg")),
    ("♻️", "recycling", include_bytes!("../../assets/emoji/267b.svg")),
    ("⚙️", "gear", include_bytes!("../../assets/emoji/2699.svg")),
    ("🔧", "wrench", include_bytes!("../../assets/emoji/1f527.svg")),
    ("💥", "collision", include_bytes!("../../assets/emoji/1f4a5.svg")),
    ("❤️", "red heart", include_bytes!("../../assets/emoji/2764.svg")),
    ("💔", "broken heart", include_bytes!("../../assets/emoji/1f494.svg")),
    ("😀", "grinning face", include_bytes!("../../assets/emoji/1f600.svg")),
    ("😃", "big smile", include_bytes!("../../assets/emoji/1f603.svg")),
    ("😁", "beaming", include_bytes!("../../assets/emoji/1f601.svg")),
    ("😆", "laughing", include_bytes!("../../assets/emoji/1f606.svg")),
    ("😂", "tears of joy", include_bytes!("../../assets/emoji/1f602.svg")),
    ("🤣", "rolling laughing", include_bytes!("../../assets/emoji/1f923.svg")),
    ("😅", "sweat smile", include_bytes!("../../assets/emoji/1f605.svg")),
    ("😊", "smiling face", include_bytes!("../../assets/emoji/1f60a.svg")),
    ("🙂", "slight smile", include_bytes!("../../assets/emoji/1f642.svg")),
    ("🙃", "upside down", include_bytes!("../../assets/emoji/1f643.svg")),
    ("😉", "wink", include_bytes!("../../assets/emoji/1f609.svg")),
    ("😇", "halo", include_bytes!("../../assets/emoji/1f607.svg")),
    ("😎", "sunglasses", include_bytes!("../../assets/emoji/1f60e.svg")),
    ("🤓", "nerd", include_bytes!("../../assets/emoji/1f913.svg")),
    ("🥳", "partying face", include_bytes!("../../assets/emoji/1f973.svg")),
    ("😍", "heart eyes", include_bytes!("../../assets/emoji/1f60d.svg")),
    ("🥰", "hearts", include_bytes!("../../assets/emoji/1f970.svg")),
    ("😘", "blowing a kiss", include_bytes!("../../assets/emoji/1f618.svg")),
    ("😋", "yum", include_bytes!("../../assets/emoji/1f60b.svg")),
    ("😜", "winking tongue", include_bytes!("../../assets/emoji/1f61c.svg")),
    ("🤪", "zany", include_bytes!("../../assets/emoji/1f92a.svg")),
    ("🤗", "hug", include_bytes!("../../assets/emoji/1f917.svg")),
    ("🤫", "shush", include_bytes!("../../assets/emoji/1f92b.svg")),
    ("🤔", "thinking face", include_bytes!("../../assets/emoji/1f914.svg")),
    ("🤨", "raised eyebrow", include_bytes!("../../assets/emoji/1f928.svg")),
    ("😐", "neutral face", include_bytes!("../../assets/emoji/1f610.svg")),
    ("😑", "expressionless", include_bytes!("../../assets/emoji/1f611.svg")),
    ("😏", "smirk", include_bytes!("../../assets/emoji/1f60f.svg")),
    ("😒", "unamused", include_bytes!("../../assets/emoji/1f612.svg")),
    ("🙄", "rolling eyes", include_bytes!("../../assets/emoji/1f644.svg")),
    ("😬", "grimacing face", include_bytes!("../../assets/emoji/1f62c.svg")),
    ("😕", "confused", include_bytes!("../../assets/emoji/1f615.svg")),
    ("😟", "worried", include_bytes!("../../assets/emoji/1f61f.svg")),
    ("🥺", "pleading", include_bytes!("../../assets/emoji/1f97a.svg")),
    ("😢", "crying face", include_bytes!("../../assets/emoji/1f622.svg")),
    ("😭", "sobbing", include_bytes!("../../assets/emoji/1f62d.svg")),
    ("😰", "anxious", include_bytes!("../../assets/emoji/1f630.svg")),
    ("😱", "screaming face", include_bytes!("../../assets/emoji/1f631.svg")),
    ("😮", "open mouth", include_bytes!("../../assets/emoji/1f62e.svg")),
    ("😳", "flushed", include_bytes!("../../assets/emoji/1f633.svg")),
    ("😵", "dizzy", include_bytes!("../../assets/emoji/1f635.svg")),
    ("🤯", "exploding head", include_bytes!("../../assets/emoji/1f92f.svg")),
    ("😡", "angry face", include_bytes!("../../assets/emoji/1f621.svg")),
    ("😤", "huffing", include_bytes!("../../assets/emoji/1f624.svg")),
    ("🤬", "swearing", include_bytes!("../../assets/emoji/1f92c.svg")),
    ("🥱", "yawning", include_bytes!("../../assets/emoji/1f971.svg")),
    ("😴", "sleeping", include_bytes!("../../assets/emoji/1f634.svg")),
    ("😷", "mask", include_bytes!("../../assets/emoji/1f637.svg")),
    ("🤢", "nauseated", include_bytes!("../../assets/emoji/1f922.svg")),
    ("🥵", "hot face", include_bytes!("../../assets/emoji/1f975.svg")),
    ("🥶", "cold face", include_bytes!("../../assets/emoji/1f976.svg")),
    ("🤦", "facepalm", include_bytes!("../../assets/emoji/1f926.svg")),
    ("🤷", "shrug", include_bytes!("../../assets/emoji/1f937.svg")),
    ("🫣", "peeking eye", include_bytes!("../../assets/emoji/1fae3.svg")),
    ("😈", "devil", include_bytes!("../../assets/emoji/1f608.svg")),
    ("👻", "ghost", include_bytes!("../../assets/emoji/1f47b.svg")),
    ("💀", "skull", include_bytes!("../../assets/emoji/1f480.svg")),
    ("🤖", "robot", include_bytes!("../../assets/emoji/1f916.svg")),
    ("💩", "poop", include_bytes!("../../assets/emoji/1f4a9.svg")),
];

use std::cell::RefCell;
use std::collections::HashMap;
use tiny_skia::{FilterQuality, Pixmap, PixmapMut, PixmapPaint, Transform};

use crate::geom::Rect;
use crate::ui::paint;

/// Paint emoji `index` to fill `r`; `t` (scale and translation only) maps
/// `r`'s space to `px`. Each emoji is rasterised once per on-screen size and
/// reused: the chooser alone shows all of them on every hover.
pub fn draw(px: &mut PixmapMut, index: usize, r: Rect, t: Transform) {
    thread_local! {
        static SPRITES: RefCell<HashMap<(usize, u32, u32), Option<Pixmap>>> = RefCell::new(HashMap::new());
    }
    // The sprite is drawn at its size on screen, so it stays sharp.
    let (w, h) = ((r.w as f32 * t.sx.hypot(t.ky)).round() as u32, (r.h as f32 * t.kx.hypot(t.sy)).round() as u32);
    SPRITES.with_borrow_mut(|c| {
        if c.len() > 512 {
            c.clear(); // a bound, not an LRU: the working set is small
        }
        let sprite = c.entry((index, w, h)).or_insert_with(|| rasterise(EMOJI.get(index)?.2, w, h));
        let Some(s) = sprite else { return };
        if t.kx == 0.0 && t.ky == 0.0 {
            // Upright: put the pixels on the screen's grid as they are.
            let (x, y) = (r.x as f32 * t.sx + t.tx, r.y as f32 * t.sy + t.ty);
            px.draw_pixmap(x.round() as i32, y.round() as i32, s.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        } else {
            // Turned: map the sprite onto the box through the whole transform.
            let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
            let at = t.pre_translate(r.x as f32, r.y as f32).pre_scale(r.w as f32 / w as f32, r.h as f32 / h as f32);
            px.draw_pixmap(0, 0, s.as_ref(), &paint, at, None);
        }
    });
}

fn rasterise(svg: &[u8], w: u32, h: u32) -> Option<Pixmap> {
    let tree = resvg::usvg::Tree::from_data(svg, &crate::import::svg_options()).ok()?;
    let mut px = Pixmap::new(w, h)?;
    let size = tree.size();
    resvg::render(&tree, Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()), &mut px.as_mut());
    Some(px)
}

const COLS: usize = 16;
const CELL: f64 = 38.0;
const PAD: f64 = 10.0;

/// The chooser, sitting above the toolbar button at `anchor` and kept inside
/// a window `win_w` wide.
pub struct Grid {
    pub rect: Rect,
}

impl Grid {
    pub fn above(anchor: Rect, win_w: f64) -> Grid {
        let rows = EMOJI.len().div_ceil(COLS);
        let (w, h) = (COLS as f64 * CELL + 2.0 * PAD, rows as f64 * CELL + 2.0 * PAD);
        let x = (anchor.center().0 - w / 2.0).clamp(8.0, (win_w - w - 8.0).max(8.0));
        Grid { rect: Rect::new(x, anchor.y - h - 12.0, w, h) }
    }

    pub fn cell(&self, i: usize) -> Rect {
        let (c, r) = (i % COLS, i / COLS);
        Rect::new(self.rect.x + PAD + c as f64 * CELL, self.rect.y + PAD + r as f64 * CELL, CELL, CELL)
    }

    pub fn at(&self, x: f64, y: f64) -> Option<usize> {
        (0..EMOJI.len()).find(|&i| self.cell(i).contains(x, y))
    }

    pub fn draw(&self, px: &mut PixmapMut, chosen: usize, hover: Option<usize>, t: Transform) {
        let r = self.rect;
        paint::panel(px, r.x as f32, r.y as f32, r.w as f32, r.h as f32, 14.0, t);
        for i in 0..EMOJI.len() {
            let c = self.cell(i);
            if i == chosen || hover == Some(i) {
                let color = if i == chosen { paint::with_alpha(paint::ACCENT, 0.45) } else { paint::HOVER };
                paint::fill(px, paint::rrect(c.x as f32 + 1.0, c.y as f32 + 1.0, c.w as f32 - 2.0, c.h as f32 - 2.0, 8.0), color, t);
            }
            draw(px, i, c.inflate(-6.0), t);
        }
        if let Some(i) = hover {
            let c = self.cell(i);
            paint::pill(px, EMOJI[i].1, c.center().0 as f32, (r.y - 34.0) as f32, 12.5, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_emoji_parses_and_draws() {
        let mut px = tiny_skia::Pixmap::new(32, 32).unwrap();
        for (i, (emoji, name, _)) in EMOJI.iter().enumerate() {
            px.fill(tiny_skia::Color::TRANSPARENT);
            draw(&mut px.as_mut(), i, Rect::new(0.0, 0.0, 32.0, 32.0), Transform::identity());
            assert!(px.pixels().iter().any(|p| p.alpha() > 0), "{emoji} ({name}) drew nothing");
        }
    }

    #[test]
    fn a_turned_emoji_turns_in_place() {
        // An emoji with a 32 px box at (40, 40), turned around its centre.
        let r = Rect::new(40.0, 40.0, 32.0, 32.0);
        for deg in [30.0, 90.0, 180.0] {
            let mut px = tiny_skia::Pixmap::new(112, 112).unwrap();
            draw(&mut px.as_mut(), 0, r, Transform::from_rotate_at(deg, 56.0, 56.0));
            let drawn: Vec<(u32, u32)> = (0..112 * 112).filter(|&i| px.pixels()[i as usize].alpha() > 0).map(|i| (i % 112, i / 112)).collect();
            assert!(!drawn.is_empty(), "{deg}°: drew nothing");
            let mid = |v: Vec<u32>| (*v.iter().min().unwrap() + *v.iter().max().unwrap()) as f64 / 2.0;
            let (cx, cy) = (mid(drawn.iter().map(|p| p.0).collect()), mid(drawn.iter().map(|p| p.1).collect()));
            assert!((cx - 56.0).abs() < 4.0 && (cy - 56.0).abs() < 4.0, "{deg}°: drawn round ({cx}, {cy}), not its box's centre");
        }
    }

    #[test]
    fn grid_cells_hit_their_emoji() {
        let g = Grid::above(Rect::new(400.0, 600.0, 36.0, 36.0), 1200.0);
        let c = g.cell(13);
        assert_eq!(g.at(c.center().0, c.center().1), Some(13));
        assert_eq!(g.at(g.rect.x + 1.0, g.rect.y + 1.0), None, "padding is not a cell");
        assert!(g.rect.bottom() < 600.0);
    }
}
