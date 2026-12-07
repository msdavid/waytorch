//! The editor's behaviour, driven through its input like a user would.

use super::*;
use crate::ui::Button;

/// A 400×300 screenshot in a 1280×860 window. Settings the editor saves go
/// to a private folder, never the user's.
fn editor() -> Editor {
    static PRIVATE: std::sync::Once = std::sync::Once::new();
    PRIVATE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("waytorch-tests-{}", std::process::id()));
        // SAFETY: set once, before any editor here reads it.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
    });
    let mut ed = Editor::new(tiny_skia::Pixmap::new(400, 300).unwrap(), 1.0, None, &crate::config::Config::default());
    ed.resized(1280.0, 860.0);
    ed
}

/// Press at `a`, drag to `b`, release (image coordinates).
fn press_drag(ed: &mut Editor, a: Pt, b: Pt) {
    let m = Mods::default();
    let (a, b) = (ed.to_scene(a), ed.to_scene(b));
    ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, m);
    ed.input(Input::Move { x: b.0, y: b.1 }, m);
    ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, m);
}

/// Click at window point (x, y).
fn click_scene(ed: &mut Editor, (x, y): Pt, mods: Mods) {
    ed.input(Input::Press { x, y, button: Button::Left }, mods);
    ed.input(Input::Release { x, y, button: Button::Left }, mods);
}

/// Click at image point `p`.
fn click(ed: &mut Editor, p: Pt) {
    let s = ed.to_scene(p);
    click_scene(ed, s, Mods::default());
}

mod preview {
    //! Renders the editor offscreen: `WAYTORCH_PREVIEW=dir cargo test preview`.
    use super::*;
    use crate::ui::{Button, Keysym, Scene, View};

    #[test]
    /// The README's screenshot: `WAYTORCH_PREVIEW=dir cargo test readme_screenshot`
    /// with `dir/in.png` a 1600×1000 capture of `waytorch config`.
    fn readme_screenshot() {
        let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") else { return };
        let img = tiny_skia::Pixmap::load_png(format!("{dir}/in.png")).expect("in.png");
        let mut ed = Editor::new(img, 1.25, None, &crate::config::Config::default());
        let (w, h) = (1280.0, 860.0);
        ed.resized(w, h);
        let mods = Mods::default();
        // Strokes in image pixels.
        let stroke = |ed: &mut Editor, k: char, a: Pt, b: Pt| {
            ed.key(Keysym::from_char(k), None, mods);
            press_drag(ed, a, b);
        };
        let type_in = |ed: &mut Editor, s: &str| {
            for ch in s.chars() {
                ed.key(Keysym::from_char(ch), Some(ch.to_string()), mods);
            }
            ed.commit_text();
        };
        stroke(&mut ed, 'r', (16.0, 92.0), (196.0, 146.0));
        ed.set_color(2);
        stroke(&mut ed, 'm', (232.0, 262.0), (536.0, 262.0));
        ed.set_color(0);
        ed.arrow = crate::config::ArrowKind::Tapered;
        stroke(&mut ed, 'a', (900.0, 600.0), (560.0, 320.0));
        stroke(&mut ed, 'n', (1640.0 / 2.0, 150.0), (760.0, 180.0));
        stroke(&mut ed, 's', (960.0, 640.0), (960.0, 640.0));
        type_in(&mut ed, "Tokens like %Y work here");
        ed.key(Keysym::v, None, mods);
        ed.selected = None;
        ed.input(Input::Move { x: 1100.0, y: 700.0 }, mods);
        let k = 1.25;
        let mut px = tiny_skia::Pixmap::new((w * k) as u32, (h * k) as u32).unwrap();
        ed.draw(&mut px.as_mut(), &View { scale: k, ..View::default() });
        px.save_png(format!("{dir}/screenshot.png")).unwrap();
    }

    #[test]
    fn render_editor() {
        let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") else { return };
        let img = tiny_skia::Pixmap::load_png(format!("{dir}/in.png")).expect("in.png");
        let mut ed = Editor::new(img, 1.25, None, &crate::config::Config::default());
        let (w, h) = (1280.0, 860.0);
        ed.resized(w, h);
        let mods = Mods::default();
        let drag = |ed: &mut Editor, k: char, a: (f64, f64), b: (f64, f64)| {
            ed.key(Keysym::from_char(k), None, mods);
            ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, mods);
            for i in 1..=8 {
                let f = i as f64 / 8.0;
                ed.input(Input::Move { x: a.0 + (b.0 - a.0) * f, y: a.1 + (b.1 - a.1) * f }, mods);
            }
            ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, mods);
        };
        drag(&mut ed, 'a', (200.0, 200.0), (420.0, 330.0));
        drag(&mut ed, 'r', (500.0, 150.0), (760.0, 300.0));
        drag(&mut ed, 'e', (820.0, 160.0), (1000.0, 280.0));
        drag(&mut ed, 'm', (40.0, 470.0), (700.0, 470.0));
        drag(&mut ed, 'b', (210.0, 240.0), (440.0, 320.0));
        drag(&mut ed, 'n', (1050.0, 400.0), (1050.0, 400.0));
        drag(&mut ed, 'n', (1100.0, 450.0), (1100.0, 450.0));
        drag(&mut ed, 'n', (1150.0, 560.0), (980.0, 640.0)); // aimed by dragging
        drag(&mut ed, 'k', (30.0, 130.0), (200.0, 220.0));
        drag(&mut ed, 'v', (80.0, 200.0), (600.0, 700.0));
        drag(&mut ed, 't', (420.0, 560.0), (420.0, 560.0));
        for ch in "Hello waytorch".chars() {
            ed.key(Keysym::from_char(ch), Some(ch.to_string()), mods);
        }
        ed.commit_text();
        drag(&mut ed, 's', (800.0, 560.0), (800.0, 560.0));
        for ch in "Look here".chars() {
            ed.key(Keysym::from_char(ch), Some(ch.to_string()), mods);
        }
        ed.commit_text();
        ed.key(Keysym::v, None, mods);
        ed.input(Input::Press { x: 500.0, y: 200.0, button: Button::Left }, mods);
        ed.input(Input::Release { x: 500.0, y: 200.0, button: Button::Left }, mods);
        assert!(ed.selected.is_some(), "clicking the rectangle's edge selects it");
        // Select the pasted clone instead, so the render shows its outline.
        let clone = ed.doc.state.objects.iter().position(|o| matches!(o.shape, Shape::Image { .. }));
        ed.selected = clone;
        ed.input(Input::Move { x: 640.0, y: h - 40.0 }, mods);
        ed.hover_since = Instant::now() - Duration::from_secs(1);
        let k = 1.25;
        let mut px = tiny_skia::Pixmap::new((w * k) as u32, (h * k) as u32).unwrap();
        ed.draw(&mut px.as_mut(), &View { scale: k, ..View::default() });
        px.save_png(format!("{dir}/editor.png")).unwrap();
        // Double-clicking the text with the select tool re-enters editing.
        ed.key(Keysym::Escape, None, mods);
        ed.key(Keysym::v, None, mods);
        for _ in 0..2 {
            ed.input(Input::Press { x: 470.0, y: 572.0, button: Button::Left }, mods);
            ed.input(Input::Release { x: 470.0, y: 572.0, button: Button::Left }, mods);
        }
        assert!(ed.editing.is_some(), "double-click should edit the text");
        ed.commit_text();
        // Two emoji: one placed with a click, one dragged bigger; then the chooser.
        ed.key(Keysym::j, None, mods);
        ed.key(Keysym::Escape, None, mods); // the chooser opened; keep the first emoji
        ed.input(Input::Press { x: 900.0, y: 400.0, button: Button::Left }, mods);
        ed.input(Input::Release { x: 900.0, y: 400.0, button: Button::Left }, mods);
        ed.emoji = 49;
        ed.input(Input::Press { x: 1000.0, y: 420.0, button: Button::Left }, mods);
        ed.input(Input::Move { x: 1060.0, y: 470.0 }, mods);
        ed.input(Input::Release { x: 1060.0, y: 470.0, button: Button::Left }, mods);
        let emoji = ed.doc.state.objects.iter().filter(|o| matches!(o.shape, Shape::Emoji { .. })).count();
        assert_eq!(emoji, 2, "a click and a drag each place an emoji");
        let out = ed.doc.flatten().unwrap();
        out.save_png(format!("{dir}/flat.png")).unwrap();
        ed.key(Keysym::j, None, mods);
        ed.input(Input::Move { x: 700.0, y: h - 200.0 }, mods);
        let mut px = tiny_skia::Pixmap::new((w * k) as u32, (h * k) as u32).unwrap();
        ed.draw(&mut px.as_mut(), &View { scale: k, ..View::default() });
        px.save_png(format!("{dir}/editor-emoji.png")).unwrap();
    }
}

mod stacking {
    use super::*;
    use crate::ui::{Button, Keysym, Scene};

    /// Two overlapping filled squares; the first drawn (red) ends up below.
    fn editor() -> Editor {
        let mut ed = super::editor();
        for (x, size) in [(100.0, 2.0), (150.0, 3.0)] {
            let o = ed.new_object(Shape::Rect { r: crate::geom::Rect::new(x, 100.0, 100.0, 100.0), filled: true });
            ed.doc.state.objects.push(Object { size, ..o }); // the size tells them apart
        }
        ed
    }

    fn sizes(ed: &Editor) -> Vec<f64> {
        ed.doc.state.objects.iter().map(|o| o.size).collect()
    }

    #[test]
    fn delete_or_undo_mid_drag_ends_the_drag() {
        for key in [(Keysym::Delete, Mods::default()), (Keysym::z, Mods { ctrl: true, ..Mods::default() })] {
            let mut ed = editor();
            ed.key(Keysym::v, None, Mods::default());
            let (a, b) = (ed.to_scene((220.0, 150.0)), ed.to_scene((260.0, 180.0)));
            ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, Mods::default());
            ed.input(Input::Move { x: b.0, y: b.1 }, Mods::default());
            assert_eq!(ed.selected, Some(1), "dragging the top square");
            ed.key(key.0, None, key.1);
            // The dragged index is gone: moving on must not touch it.
            ed.input(Input::Move { x: b.0 + 30.0, y: b.1 }, Mods::default());
            ed.input(Input::Release { x: b.0 + 30.0, y: b.1, button: Button::Left }, Mods::default());
            assert!(matches!(ed.drag, Drag::None));
        }
    }

    #[test]
    fn keys_raise_and_lower_the_selection_undoably() {
        let mut ed = editor();
        let m = Mods::default();
        ed.selected = Some(0);
        ed.key(Keysym::Page_Up, None, m);
        assert_eq!(sizes(&ed), [3.0, 2.0]);
        assert_eq!(ed.selected, Some(1), "the selection follows the object");
        ed.key(Keysym::Home, None, m);
        assert!(ed.toast.as_ref().is_some_and(|(s, _)| s == "Already at the front"));
        ed.key(Keysym::End, None, m);
        assert_eq!((sizes(&ed), ed.selected), (vec![2.0, 3.0], Some(0)));
        ed.key(Keysym::z, None, Mods { ctrl: true, ..m });
        assert_eq!(sizes(&ed), [3.0, 2.0], "each move is one undo step");
    }

    #[test]
    fn ctrl_click_selects_the_object_underneath() {
        let mut ed = editor();
        let (x, y) = ed.to_scene((175.0, 150.0)); // where both squares overlap
        let click = |ed: &mut Editor, ctrl| {
            let m = Mods { ctrl, ..Mods::default() };
            ed.input(Input::Press { x, y, button: Button::Left }, m);
            ed.input(Input::Release { x, y, button: Button::Left }, m);
        };
        click(&mut ed, false);
        assert_eq!(ed.selected, Some(1), "a plain click takes the top one");
        click(&mut ed, true);
        assert_eq!(ed.selected, Some(0));
        click(&mut ed, true);
        assert_eq!(ed.selected, Some(1), "and round again");
    }
}

mod pictures {
    use super::*;
    use crate::ui::{Button, Keysym, Scene};

    #[test]
    fn a_picture_lands_as_an_object_you_can_move_and_undo() {
        let mut ed = editor();
        let mut pic = tiny_skia::Pixmap::new(1000, 500).unwrap();
        pic.fill(tiny_skia::Color::from_rgba8(0, 200, 0, 255));
        ed.add_picture(pic);
        assert_eq!(ed.doc.base().width(), 400, "the canvas stays the screenshot");
        assert_eq!(ed.selected, Some(0), "selected, ready to drag");
        let Shape::Image { r, framed: false, .. } = ed.doc.state.objects[0].shape else { panic!("not a picture") };
        assert_eq!((r.w, r.h), (200.0, 100.0), "half the view, proportions kept");
        assert_eq!(r.center(), (200.0, 150.0), "centred");

        let m = Mods::default();
        let (a, b) = (ed.to_scene(r.center()), ed.to_scene((r.center().0 + 50.0, r.center().1 + 20.0)));
        ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, m);
        ed.input(Input::Move { x: b.0, y: b.1 }, m);
        ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, m);
        let Shape::Image { r: moved, .. } = ed.doc.state.objects[0].shape else { panic!() };
        assert_eq!((moved.x - r.x, moved.y - r.y), (50.0, 20.0));

        let out = ed.doc.flatten().unwrap();
        assert_eq!(out.pixel(250, 170).unwrap().green(), 200, "drawn into the export");
        assert_eq!(out.pixel(10, 10).unwrap().alpha(), 0, "the rest is still the screenshot");

        ed.key(Keysym::z, None, Mods { ctrl: true, ..m });
        ed.key(Keysym::z, None, Mods { ctrl: true, ..m });
        assert!(ed.doc.state.objects.is_empty(), "undo takes back the move, then the picture");
    }
}

mod counters {
    use super::*;
    use crate::ui::Keysym;

    fn editor() -> Editor {
        let mut ed = super::editor();
        ed.key(Keysym::n, None, Mods::default());
        ed
    }

    fn counter(ed: &Editor, i: usize) -> (Pt, Option<doc::Tail>, f64) {
        let o = &ed.doc.state.objects[i];
        let Shape::Counter { c, tail, .. } = o.shape else { panic!("not a counter") };
        (c, tail, o.size)
    }

    fn handle(ed: &Editor) -> Pt {
        ed.doc.state.objects[0].handles()[0].1
    }

    #[test]
    fn a_click_gives_a_tail_down_and_left() {
        let mut ed = editor();
        press_drag(&mut ed, (100.0, 100.0), (100.0, 100.0));
        let (c, tail, _) = counter(&ed, 0);
        assert_eq!((c, tail), ((100.0, 100.0), Some(doc::Tail::DEFAULT)));
        let tip = handle(&ed);
        assert!(tip.0 < c.0 && tip.1 > c.1, "down and left: {tip:?}");
    }

    #[test]
    fn the_tail_turns_and_stretches_within_limits() {
        let mut ed = editor();
        press_drag(&mut ed, (100.0, 100.0), (130.0, 100.0)); // aim right, a little way out
        let (c, tail, r) = counter(&ed, 0);
        let tail = tail.unwrap();
        assert_eq!((c, tail.angle), ((100.0, 100.0), 0.0), "the bubble stays where pressed");
        assert!((tail.len - 30.0 / r).abs() < 1e-9, "the tip is where the drag ended");
        assert!(ed.doc.state.objects[0].hit(127.0, 100.0, 1.0), "the tail is part of the object");
        assert!(!ed.doc.state.objects[0].hit(140.0, 100.0, 1.0));

        ed.selected = Some(0);
        let h = handle(&ed);
        press_drag(&mut ed, h, (100.0, 900.0)); // swing it down, much too far
        let (_, tail, _) = counter(&ed, 0);
        let tail = tail.unwrap();
        assert_eq!(tail.angle, std::f64::consts::FRAC_PI_2);
        assert_eq!(tail.len, 3.5, "stretches only so far");

        let h = handle(&ed);
        press_drag(&mut ed, h, (100.0, 100.0 + r * 1.05)); // just outside the bubble
        assert_eq!(counter(&ed, 0).1.unwrap().len, 1.4, "never shorter than a stub");

        let h = handle(&ed);
        press_drag(&mut ed, h, (102.0, 101.0)); // into the bubble: no tail
        assert_eq!(counter(&ed, 0).1, None);
        let px = ed.doc.flatten().unwrap();
        assert_eq!(px.pixel(100, (100.0 + r * 1.3) as u32).unwrap().alpha(), 0, "nothing drawn below the bubble");
        assert!((doc::dist(c, handle(&ed)) - r).abs() < 1e-9, "a hidden tail's handle waits on the rim");

        press_drag(&mut ed, (300.0, 250.0), (300.0, 250.0)); // click elsewhere: deselects, places #2
        ed.key(Keysym::z, None, Mods { ctrl: true, ..Mods::default() });
        ed.key(Keysym::z, None, Mods { ctrl: true, ..Mods::default() });
        assert_eq!(counter(&ed, 0).1.unwrap().len, 1.4, "each change is one undo step");
    }
}

mod pointer {
    use super::*;
    use crate::ui::{Button, Keysym, Scene};

    #[test]
    fn the_pointer_matches_what_a_press_would_do() {
        let mut ed = editor();
        let none = Mods::default();
        let at = |ed: &mut Editor, p: Pt, mods: Mods| {
            let s = ed.to_scene(p);
            ed.input(Input::Move { x: s.0, y: s.1 }, mods);
            ed.cursor(mods)
        };
        ed.key(Keysym::r, None, none);
        let (a, b) = (ed.to_scene((100.0, 100.0)), ed.to_scene((200.0, 160.0)));
        ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, none);
        ed.input(Input::Move { x: b.0, y: b.1 }, none);
        ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, none);
        ed.selected = Some(0);

        assert_eq!(at(&mut ed, (300.0, 250.0), none), Cursor::Crosshair, "drawing tool on empty canvas");
        assert_eq!(at(&mut ed, (300.0, 250.0), Mods { alt: true, ..none }), Cursor::Grab, "Alt pans");
        let r = match ed.doc.state.objects[0].shape {
            Shape::Rect { r, .. } => r,
            _ => unreachable!(),
        };
        assert_eq!(at(&mut ed, (r.x, r.y), none), Cursor::NwseResize);
        assert_eq!(at(&mut ed, (r.right(), r.y), none), Cursor::NeswResize);
        assert_eq!(at(&mut ed, (r.center().0, r.bottom()), none), Cursor::NsResize);
        assert_eq!(at(&mut ed, (r.x, r.center().1), none), Cursor::EwResize);

        // Dragging a corner keeps its arrows the whole way.
        let s = ed.to_scene((r.right(), r.bottom()));
        ed.input(Input::Press { x: s.0, y: s.1, button: Button::Left }, none);
        ed.input(Input::Move { x: s.0 + 40.0, y: s.1 + 9.0 }, none);
        assert_eq!(ed.cursor(none), Cursor::NwseResize);
        ed.input(Input::Release { x: s.0 + 40.0, y: s.1 + 9.0, button: Button::Left }, none);

        ed.key(Keysym::j, None, none);
        let cell = ed.grid().cell(0).center();
        ed.input(Input::Move { x: cell.0, y: cell.1 }, none);
        assert_eq!(ed.cursor(none), Cursor::Pointer, "an emoji to pick");
        ed.input(Input::Move { x: 5.0, y: 5.0 }, none);
        assert_eq!(ed.cursor(none), Cursor::Default, "outside the chooser a click only closes it");
    }
}

mod size_control {
    use super::*;
    use crate::ui::{Button, Keysym, Scene};

    #[test]
    fn it_shows_and_steps_the_selected_objects_own_size() {
        let mut ed = editor();
        let none = Mods::default();
        ed.key(Keysym::a, None, none);
        let drawn = ed.size();
        let (a, b) = (ed.to_scene((50.0, 50.0)), ed.to_scene((200.0, 120.0)));
        ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, none);
        ed.input(Input::Move { x: b.0, y: b.1 }, none);
        ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, none);
        for _ in 0..5 {
            ed.key(Keysym::bracketright, None, none); // the tool's size moves on
        }
        ed.key(Keysym::v, None, none);
        ed.selected = Some(0);
        assert!(ed.size_tool().has_size(), "a selected arrow has a size even with the select tool");
        assert_eq!(ed.size(), drawn, "shows the arrow's own size, not the tool's");
        ed.input(Input::Scroll { x: a.0, y: a.1, steps: -1.0 }, none);
        assert_eq!(ed.size(), drawn + 1.0, "one step from the arrow's size");
        ed.selected = None;
        assert!(!ed.size_tool().has_size(), "select tool, nothing selected: no size");
    }
}

mod bubbles {
    use super::*;
    use crate::ui::{Button, Keysym, Scene};

    #[test]
    fn a_bubble_is_text_in_a_filled_shape_with_an_aimable_tail() {
        let mut ed = editor();
        let none = Mods::default();
        ed.key(Keysym::s, None, none);
        assert_eq!(ed.tool, Tool::Bubble);
        click(&mut ed, (100.0, 100.0));
        for ch in "Hi".chars() {
            ed.key(Keysym::from_char(ch), Some(ch.to_string()), none);
        }
        let Shape::Text { ref text, bubble: Some(b), .. } = ed.doc.state.objects[0].shape else { panic!("not a bubble") };
        assert_eq!(text, "Hi");
        assert!(b.tail.is_some(), "a click gives a tail");
        assert_eq!(Tool::for_shape(&ed.doc.state.objects[0].shape), Tool::Bubble);

        // Filled behind the text, and the tail reaches below it.
        let o = ed.doc.state.objects[0].clone();
        let px = ed.doc.flatten().unwrap();
        let tx = o.text_area().unwrap();
        assert!(px.pixel((tx.x - 3.0) as u32, tx.center().1 as u32).unwrap().alpha() > 0, "filled around the text");
        let tip = o.handles()[0].1;
        assert!(tip.1 > 100.0, "tail points down: {tip:?}");

        // The tail aims, but only so far; into the bubble hides it.
        let h = ed.to_scene(tip);
        let far = ed.to_scene((350.0, 290.0));
        ed.input(Input::Press { x: h.0, y: h.1, button: Button::Left }, none);
        ed.input(Input::Move { x: far.0, y: far.1 }, none);
        ed.input(Input::Release { x: far.0, y: far.1, button: Button::Left }, none);
        let o = &ed.doc.state.objects[0];
        let tip = o.handles()[0].1;
        assert!(tip.0 > 110.0 && tip.1 > 110.0, "aimed down-right: {tip:?}");
        assert!(tip.0 < 250.0, "but not all the way: {tip:?}");

        // Typing more keeps going after the handle drag; the text tool makes plain text.
        ed.commit_text();
        ed.key(Keysym::t, None, none);
        click(&mut ed, (300.0, 40.0));
        ed.key(Keysym::x, Some("x".into()), none);
        assert!(matches!(ed.doc.state.objects[1].shape, Shape::Text { bubble: None, .. }));
    }
}

mod text_pointer {
    use super::*;
    use crate::ui::{Keysym, Scene};

    fn cursor_at(ed: &mut Editor, p: Pt) -> Cursor {
        let s = ed.to_scene(p);
        ed.input(Input::Move { x: s.0, y: s.1 }, Mods::default());
        ed.cursor(Mods::default())
    }

    #[test]
    fn letters_take_the_caret_and_the_border_moves() {
        let mut ed = editor();
        let none = Mods::default();
        for (key, at) in [(Keysym::s, (100.0, 100.0)), (Keysym::t, (100.0, 220.0))] {
            ed.key(key, None, none);
            press_drag(&mut ed, at, at);
            for ch in "Hello".chars() {
                ed.key(Keysym::from_char(ch), Some(ch.to_string()), none);
            }
            let i = ed.editing.unwrap();
            let r = ed.doc.state.objects[i].text_area().unwrap();
            let (mid, edge) = (r.center(), (r.x - 1.0, r.center().1));
            assert_eq!(cursor_at(&mut ed, mid), Cursor::Text, "over the letters");
            assert_eq!(cursor_at(&mut ed, edge), Cursor::Move, "on the border");

            // Dragging the letters does not move it; dragging the border does.
            press_drag(&mut ed, mid, (mid.0 + 40.0, mid.1));
            assert_eq!(ed.doc.state.objects[i].text_area().unwrap(), r);
            assert_eq!(ed.editing, Some(i), "still typing");
            press_drag(&mut ed, edge, (edge.0 + 40.0, edge.1 + 10.0));
            let moved = ed.doc.state.objects[i].text_area().unwrap();
            assert_eq!((moved.x - r.x, moved.y - r.y), (40.0, 10.0));
            ed.commit_text();

            // With the tool still active, a click on the letters edits it again.
            press_drag(&mut ed, moved.center(), moved.center());
            assert_eq!(ed.editing, Some(i));
            ed.commit_text();
        }
    }
}

mod tail_handles {
    use super::*;
    use crate::ui::Keysym;

    #[test]
    fn the_counter_and_bubble_tools_grab_tails_without_selecting() {
        let mut ed = editor();
        let none = Mods::default();
        ed.key(Keysym::n, None, none);
        press_drag(&mut ed, (100.0, 100.0), (100.0, 100.0));
        assert_eq!(ed.selected, None, "a fresh step stays unselected");
        assert_eq!(ed.with_handles(), vec![0], "but its tail handle shows");
        let tip = ed.doc.state.objects[0].handles()[0].1;
        press_drag(&mut ed, tip, (100.0, 160.0));
        assert_eq!(ed.doc.state.objects.len(), 1, "grabbing the tail places no new step");
        let Shape::Counter { tail: Some(t), .. } = ed.doc.state.objects[0].shape else { panic!() };
        assert_eq!(t.angle, std::f64::consts::FRAC_PI_2);

        ed.key(Keysym::s, None, none);
        assert!(ed.with_handles().is_empty(), "the bubble tool shows bubbles' handles, not steps'");
        press_drag(&mut ed, (250.0, 100.0), (250.0, 100.0));
        ed.key(Keysym::h, Some("h".into()), none);
        ed.commit_text();
        ed.selected = None;
        assert_eq!(ed.with_handles(), vec![1]);
        let tip = ed.doc.state.objects[1].handles()[0].1;
        press_drag(&mut ed, tip, (330.0, 60.0));
        assert_eq!(ed.doc.state.objects.len(), 2, "grabbing the tail starts no new bubble");
        let tip2 = ed.doc.state.objects[1].handles()[0].1;
        assert!(tip2.0 > tip.0 && tip2.1 < tip.1, "the tail turned up and right: {tip:?} -> {tip2:?}");
    }
}

mod empty_text {
    use super::*;
    use crate::ui::{Button, Keysym, Scene};

    fn at(ed: &Editor, p: Pt) -> Pt {
        ed.to_scene(p)
    }

    #[test]
    fn an_empty_bubble_survives_aiming_moving_and_esc_mid_drag() {
        for tool in [Keysym::s, Keysym::t] {
            let mut ed = editor();
            let m = Mods::default();
            ed.key(tool, None, m);
            let p = at(&ed, (100.0, 100.0));
            ed.input(Input::Press { x: p.0, y: p.1, button: Button::Left }, m);
            ed.input(Input::Release { x: p.0, y: p.1, button: Button::Left }, m);
            let i = ed.editing.expect("typing");
            // The tail's dot (if any), then the border: grab, drag, release;
            // nothing typed yet. Each looked up afresh, as the last drag moved it.
            for step in 0..2 {
                let o = &ed.doc.state.objects[i];
                let tx = o.text_area().unwrap();
                let border = (tx.x - 2.0, tx.center().1);
                let g = if step == 0 { o.handles().first().map_or(border, |h| h.1) } else { border };
                let (a, b) = (at(&ed, g), at(&ed, (g.0 + 30.0, g.1 + 40.0)));
                ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, m);
                ed.input(Input::Move { x: b.0, y: b.1 }, m);
                ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, m);
            }
            assert_eq!(ed.editing, Some(i), "still typing into it");
            ed.key(Keysym::h, Some("h".into()), m);
            // Esc in the middle of a drag on an empty text.
            ed.key(Keysym::BackSpace, None, m);
            let o = ed.doc.state.objects[i].clone();
            let g = o.handles().first().map(|h| h.1).unwrap_or((o.bounds().x, o.bounds().center().1));
            let a = at(&ed, g);
            ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, m);
            ed.key(Keysym::Escape, None, m);
            ed.input(Input::Move { x: a.0 + 20.0, y: a.1 + 20.0 }, m);
            ed.input(Input::Release { x: a.0 + 20.0, y: a.1 + 20.0, button: Button::Left }, m);
            let mut px = tiny_skia::Pixmap::new(1280, 860).unwrap();
            ed.draw(&mut px.as_mut(), &crate::ui::View { size: (1280.0, 860.0), scale: 1.0, ..Default::default() });
        }
    }
}

mod options_bar {
    use super::*;
    use crate::ui::{Keysym, Scene};
    use toolbar::Opt;

    fn opt(ed: &mut Editor, o: Opt, mods: Mods) {
        let r = ed.toolbar.item_rect(Item::Opt(o)).unwrap();
        click_scene(ed, r.center(), mods);
    }

    fn render(ed: &mut Editor) {
        let mut px = tiny_skia::Pixmap::new(1280, 860).unwrap();
        ed.draw(&mut px.as_mut(), &crate::ui::View { size: (1280.0, 860.0), scale: 1.0, ..Default::default() });
    }

    #[test]
    fn the_bar_shows_with_text_tools_and_restyles_what_is_typed() {
        let none = Mods::default();
        let mut ed = editor();
        assert_eq!(ed.bar(), Some(toolbar::Bar::Arrow), "the arrow tool shows its own bar");
        let bar = ed.toolbar.item_rect(Item::Opt(Opt::Snap)).unwrap();
        assert!(ed.toolbar.item_at(bar.center().0, bar.center().1, ed.bar()).is_none_or(|(i, _)| i != Item::Opt(Opt::Snap)), "hidden buttons do not catch clicks");

        ed.key(Keysym::t, None, none);
        assert_eq!(ed.options_tool(), Some(Tool::Text));
        let b = ed.toolbar.opts_bounds(toolbar::Bar::Text);
        assert!(b.right() > 1200.0 && (b.w - toolbar::HEIGHT).abs() < 1e-9, "at the right edge, as thick as the main bar");
        opt(&mut ed, Opt::Snap, none);
        opt(&mut ed, Opt::Noise, none);
        opt(&mut ed, Opt::Noise, none);
        opt(&mut ed, Opt::Noise, Mods { shift: true, ..none });
        assert!(ed.looks.0.snap && ed.looks.0.noise == 1, "the text tool's look changed");
        assert!(!ed.looks.1.blends(), "the bubble's did not");
        opt(&mut ed, Opt::Soft, none);
        assert_eq!(ed.looks.0.soft, 0.1, "softness steps by a tenth of a pixel");
        opt(&mut ed, Opt::Soft, Mods { shift: true, ..none });
        opt(&mut ed, Opt::Soft, Mods { shift: true, ..none });
        assert_eq!(ed.looks.0.soft, TextLook::SOFT_MAX, "stepping down from off wraps to the most");
        for _ in 0..15 {
            opt(&mut ed, Opt::Soft, Mods { shift: true, ..none });
        }
        assert_eq!(ed.looks.0.soft, 0.0, "fifteen tenths down, no drift");

        // While typing, the bar changes that text and typing carries on.
        let p = ed.to_scene((100.0, 100.0));
        click_scene(&mut ed, p, none);
        ed.key(Keysym::h, Some("h".into()), none);
        opt(&mut ed, Opt::Fringe, none);
        assert!(ed.editing.is_some(), "still typing");
        ed.key(Keysym::i, Some("i".into()), none);
        let Shape::Text { look, text, .. } = &ed.doc.state.objects[0].shape else { panic!() };
        assert!(look.fringe && look.snap && look.noise == 1);
        assert_eq!(text, "hi");
        render(&mut ed);
        ed.commit_text();

        // The select tool shows the bar for a selected text only.
        ed.key(Keysym::v, None, none);
        ed.selected = None;
        assert_eq!(ed.options_tool(), None, "the select tool has no bar of its own");
        ed.selected = Some(0);
        assert_eq!(ed.options_tool(), Some(Tool::Text));

        // The font list: filter, pick; the text uses it.
        opt(&mut ed, Opt::Font, none);
        assert!(ed.fonts.is_some());
        if let Some(family) = crate::ui::text::families().first().cloned() {
            for ch in family.chars().take(4) {
                ed.key(Keysym::from_char(ch), Some(ch.to_string()), none);
            }
            render(&mut ed);
            let f = ed.fonts.as_ref().unwrap();
            let r = f.rect();
            let at = (0..r.h as i32).map(|dy| (r.x + 40.0, r.y + dy as f64)).find(|&(x, y)| f.at(x, y) == Some(Some(family.as_str())));
            click_scene(&mut ed, at.expect("family listed"), none);
            let Shape::Text { look, .. } = &ed.doc.state.objects[0].shape else { panic!() };
            assert_eq!(look.font, family);
            assert!(ed.fonts.is_none(), "picking closes the list");
        }
        ed.key(Keysym::z, None, Mods { ctrl: true, ..none });
        let Shape::Text { look, .. } = &ed.doc.state.objects[0].shape else { panic!() };
        assert!(look.font.is_empty(), "undone");

        // Esc closes the list; right-click no longer opens anything.
        opt(&mut ed, Opt::Font, none);
        ed.key(Keysym::Escape, None, none);
        assert!(ed.fonts.is_none());
    }
}

mod blend_preview {
    //! `WAYTORCH_PREVIEW=dir cargo test blend_preview`: each look side by side.
    use super::*;
    use crate::ui::{Button, Scene};

    #[test]
    fn looks() {
        let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") else { return };
        let mut img = tiny_skia::Pixmap::new(560, 330).unwrap();
        img.fill(tiny_skia::Color::from_rgba8(246, 246, 248, 255));
        let mut ed = Editor::new(img, 1.0, None, &crate::config::Config::default());
        ed.resized(1280.0, 860.0);
        let plain = TextLook::default();
        let rows = [
            ("Plain", plain.clone()),
            ("Soft 0.2", TextLook { soft: 0.2, ..plain.clone() }),
            ("Soft 0.5", TextLook { soft: 0.5, ..plain.clone() }),
            ("JPEG 3", TextLook { noise: 3, ..plain.clone() }),
            ("JPEG 10", TextLook { noise: 10, ..plain.clone() }),
            ("JPEG 20", TextLook { noise: 20, ..plain.clone() }),
        ];
        for (i, (name, look)) in rows.into_iter().enumerate() {
            ed.looks.0 = look;
            ed.set_tool(Tool::Text);
            ed.sizes[Tool::Text.index()] = 15.0;
            ed.color = 6; // near-black
            let p = ed.to_scene((20.0, 30.0 + i as f64 * 50.0));
            ed.input(Input::Press { x: p.0, y: p.1, button: Button::Left }, Mods::default());
            ed.input(Input::Release { x: p.0, y: p.1, button: Button::Left }, Mods::default());
            for ch in format!("{name}: The quick brown fox, 0123").chars() {
                ed.key(crate::ui::Keysym::from_char(ch), Some(ch.to_string()), Mods::default());
            }
            ed.commit_text();
        }
        ed.doc.flatten().unwrap().save_png(format!("{dir}/looks.png")).unwrap();
        ed.set_tool(Tool::Bubble);
        ed.looks.1 = TextLook { snap: true, noise: 4, ..TextLook::default() };
        let mut px = tiny_skia::Pixmap::new(1280, 860).unwrap();
        ed.draw(&mut px.as_mut(), &crate::ui::View { size: (1280.0, 860.0), scale: 1.0, ..Default::default() });
        px.save_png(format!("{dir}/panel.png")).unwrap();
    }
}

mod arrow_kinds {
    use super::*;
    use crate::ui::{Button, Keysym, Scene};
    use toolbar::Opt;

    #[test]
    fn the_bar_picks_a_kind_and_curved_arrows_bend() {
        let mut ed = editor();
        let none = Mods::default();
        ed.key(Keysym::a, None, none);
        for (i, k) in ArrowKind::ALL.into_iter().enumerate() {
            let c = ed.toolbar.item_rect(Item::Opt(Opt::Arrow(k))).unwrap().center();
            ed.input(Input::Press { x: c.0, y: c.1, button: Button::Left }, none);
            ed.input(Input::Release { x: c.0, y: c.1, button: Button::Left }, none);
            let y = 30.0 + i as f64 * 50.0;
            press_drag(&mut ed, (40.0, y), (300.0, y));
            let Shape::Arrow { kind, .. } = ed.doc.state.objects[i].shape else { panic!() };
            assert_eq!(kind, k);
            let o = &ed.doc.state.objects[i];
            assert!(o.hit(170.0, y, 1.0) || k == ArrowKind::Curved, "{k:?} hit on its line");
            let px = ed.doc.flatten().unwrap();
            // Inked just before the tip (a block arrow is hollow, so its outline is at the very tip).
            let inked = (296..=301).any(|x| px.pixel(x, y as u32).unwrap().alpha() > 0);
            assert!(inked || k == ArrowKind::Curved, "{k:?} drawn at its tip");
        }
        // A curved arrow has a bend dot in the middle; dragging it bends more.
        ed.selected = Some(3);
        let o = ed.doc.state.objects[3].clone();
        let (_, apex) = o.handles().into_iter().find(|(h, _)| *h == doc::Handle::Bend).expect("bend handle");
        assert!(o.hit(apex.0, apex.1, 1.0), "the curve runs through its dot");
        press_drag(&mut ed, apex, (apex.0, apex.1 - 40.0));
        let Shape::Arrow { bend, .. } = ed.doc.state.objects[3].shape else { panic!() };
        assert!(bend > 0.2, "bent further: {bend}");
        // The bar restyles a selected arrow, undoably.
        let c = ed.toolbar.item_rect(Item::Opt(Opt::Arrow(ArrowKind::Block))).unwrap().center();
        ed.key(Keysym::v, None, none);
        ed.selected = Some(0);
        ed.input(Input::Press { x: c.0, y: c.1, button: Button::Left }, none);
        ed.input(Input::Release { x: c.0, y: c.1, button: Button::Left }, none);
        assert!(matches!(ed.doc.state.objects[0].shape, Shape::Arrow { kind: ArrowKind::Block, .. }));
        ed.key(Keysym::z, None, Mods { ctrl: true, ..none });
        assert!(matches!(ed.doc.state.objects[0].shape, Shape::Arrow { kind: ArrowKind::Plain, .. }));
        if let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") {
            ed.key(Keysym::a, None, none);
            let mut px = tiny_skia::Pixmap::new(1280, 860).unwrap();
            ed.draw(&mut px.as_mut(), &crate::ui::View { size: (1280.0, 860.0), scale: 1.0, ..Default::default() });
            px.save_png(format!("{dir}/arrow-kinds.png")).unwrap();
        }
    }
}
