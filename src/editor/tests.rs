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
        assert_eq!(ed.selected, Some(0), "the arrow just drawn is selected");
        ed.key(Keysym::Escape, None, none);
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
        assert_eq!(ed.selected, Some(0), "a fresh step is selected");
        assert_eq!(ed.with_handles(), vec![0], "but its tail handle shows");
        let tip = ed.doc.state.objects[0].handles()[0].1;
        press_drag(&mut ed, tip, (100.0, 160.0));
        assert_eq!(ed.doc.state.objects.len(), 1, "grabbing the tail places no new step");
        let Shape::Counter { tail: Some(t), .. } = ed.doc.state.objects[0].shape else { panic!() };
        assert!((t.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{}", t.angle);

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
            if ed.selected.is_some() {
                ed.key(Keysym::Escape, None, none); // else the bar restyles the arrow just drawn
            }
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

mod clones {
    use super::*;

    /// The alpha of pixel (x, y) in the flattened document.
    fn alpha(ed: &Editor, (x, y): (u32, u32)) -> u8 {
        ed.doc.flatten().unwrap().pixel(x, y).unwrap().alpha()
    }

    #[test]
    fn a_clone_has_no_border_until_the_wheel_gives_it_one() {
        let mut ed = editor();
        ed.set_tool(Tool::Clone);
        press_drag(&mut ed, (100.0, 100.0), (160.0, 140.0));
        let Shape::Image { r, .. } = ed.doc.state.objects[0].shape else { panic!("no clone") };
        ed.selected = Some(0);
        let edge = ((r.x + r.w / 2.0) as u32, r.y as u32);
        assert_eq!(ed.size(), 0.0, "a new clone has no border");
        assert_eq!(alpha(&ed, edge), 0, "nothing drawn on the clone's edge");

        let at = ed.to_scene((r.x + 10.0, r.y + 10.0));
        let none = Mods::default();
        for _ in 0..3 {
            ed.input(Input::Scroll { x: at.0, y: at.1, steps: -1.0 }, none);
        }
        assert_eq!(ed.size(), 3.0, "the wheel grows the border");
        assert_eq!(alpha(&ed, edge), 255, "a solid border on the edge");

        for _ in 0..5 {
            ed.input(Input::Scroll { x: at.0, y: at.1, steps: 1.0 }, none);
        }
        assert_eq!(ed.size(), 0.0, "the wheel takes the border away again");
        assert_eq!(alpha(&ed, edge), 0);
    }
}

mod expand {
    use super::*;
    use crate::config::Expand;
    use crate::ui::{Scene, View};

    const BLUE: (u8, u8, u8) = (150, 200, 240);

    /// A light blue 400×300 screenshot with a white line of "text" along
    /// its left edge, in a 1280×860 window.
    fn blue_editor() -> Editor {
        let _ = editor(); // settings go to the private folder
        let mut img = tiny_skia::Pixmap::new(400, 300).unwrap();
        img.fill(tiny_skia::Color::from_rgba8(BLUE.0, BLUE.1, BLUE.2, 255));
        let mut white = tiny_skia::Paint::default();
        white.set_color(tiny_skia::Color::WHITE);
        img.fill_rect(tiny_skia::Rect::from_xywh(2.0, 40.0, 5.0, 60.0).unwrap(), &white, tiny_skia::Transform::identity(), None);
        let mut ed = Editor::new(img, 1.0, None, &crate::config::Config::default());
        ed.resized(1280.0, 860.0);
        ed
    }

    fn rgba(p: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = p.pixel(x, y).unwrap().demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    /// The editor as the user sees it, and the colour at image point `p`.
    fn on_screen(ed: &mut Editor, p: Pt) -> [u8; 4] {
        let mut px = tiny_skia::Pixmap::new(1280, 860).unwrap();
        ed.draw(&mut px.as_mut(), &View { scale: 1.0, size: (1280.0, 860.0), ..View::default() });
        let (x, y) = ed.to_scene(p);
        rgba(&px, x as u32, y as u32)
    }

    #[test]
    fn a_crop_past_the_edge_grows_the_canvas_in_the_edge_colour() {
        let mut ed = blue_editor();
        ed.set_tool(Tool::Crop);
        press_drag(&mut ed, (-40.0, 0.0), (400.0, 300.0));
        let out = ed.doc.flatten().unwrap();
        assert_eq!((out.width(), out.height()), (440, 300), "40 px more on the left");
        assert_eq!(rgba(&out, 10, 70), [BLUE.0, BLUE.1, BLUE.2, 255], "the text in the strip does not win");
        assert_eq!(rgba(&out, 50, 150), [BLUE.0, BLUE.1, BLUE.2, 255], "the screenshot moved right");
        assert_eq!(on_screen(&mut ed, (-20.0, 150.0)), [BLUE.0, BLUE.1, BLUE.2, 255], "the editor shows it too");
    }

    #[test]
    fn transparent_expansion_is_undoable() {
        let mut ed = blue_editor();
        ed.set_tool(Tool::Crop);
        press_drag(&mut ed, (0.0, -30.0), (400.0, 300.0));
        ed.click_opt(toolbar::Opt::Expand(Expand::Transparent), 1);
        let out = ed.doc.flatten().unwrap();
        assert_eq!((out.width(), out.height()), (400, 330));
        assert_eq!(rgba(&out, 200, 10)[3], 0, "transparent above the screenshot");
        ed.undo(false);
        assert_eq!(ed.doc.state.expand, Expand::Edge);
        assert_eq!(rgba(&ed.doc.flatten().unwrap(), 200, 10)[3], 255);
    }

    #[test]
    fn marks_past_the_canvas_are_cut_on_screen_as_in_the_copy() {
        let mut ed = blue_editor();
        ed.set_tool(Tool::Rect);
        ed.filled = true;
        press_drag(&mut ed, (-60.0, 100.0), (60.0, 160.0));
        let red = on_screen(&mut ed, (30.0, 130.0));
        assert_eq!(red[..3], [0xFF, 0x3B, 0x30], "on the screenshot: drawn");
        let bg = crate::ui::paint::WINDOW_BG.to_color_u8();
        assert_eq!(on_screen(&mut ed, (-30.0, 130.0))[..3], [bg.red(), bg.green(), bg.blue()], "past it: cut");

        // Grow the canvas over that part: now it shows, and is copied.
        ed.set_tool(Tool::Crop);
        press_drag(&mut ed, (-50.0, 0.0), (400.0, 300.0));
        assert_eq!(on_screen(&mut ed, (-30.0, 130.0))[..3], red[..3], "on the grown canvas: drawn");
        assert_eq!(rgba(&ed.doc.flatten().unwrap(), 20, 130)[..3], red[..3]);
    }
}

mod rotation {
    use super::*;
    use crate::editor::doc::Handle;
    use crate::ui::Keysym;

    /// A filled 100×40 rectangle centred at (200, 150), selected.
    fn bar() -> Editor {
        let mut ed = editor();
        ed.set_tool(Tool::Rect);
        ed.filled = true;
        press_drag(&mut ed, (150.0, 130.0), (250.0, 170.0));
        ed.set_tool(Tool::Select);
        ed.selected = Some(0);
        ed
    }

    fn handle(ed: &Editor, which: Handle) -> Pt {
        ed.handles_of(0).into_iter().find(|(h, _)| *h == which).map(|(_, p)| p).expect("the handle")
    }

    fn ink(ed: &Editor, (x, y): Pt) -> bool {
        ed.doc.flatten().unwrap().pixel(x as u32, y as u32).unwrap().alpha() > 0
    }

    #[test]
    fn the_turning_handle_turns_a_rectangle() {
        let mut ed = bar();
        let h = handle(&ed, Handle::Rotate);
        assert!((h.0 - 200.0).abs() < 1e-6 && h.1 < 140.0, "straight above the middle: {h:?}");
        // From straight above the centre to straight right of it: a quarter turn.
        press_drag(&mut ed, h, (200.0 + (150.0 - h.1), 150.0));
        assert!((ed.doc.state.objects[0].angle - 90.0).abs() < 1e-6);
        assert!(ink(&ed, (200.0, 190.0)) && !ink(&ed, (240.0, 150.0)), "now tall and thin");
        assert!(ed.doc.object_at(200.0, 190.0, 0.0) == Some(0), "a click finds it where it shows");
        assert!(ed.doc.object_at(240.0, 150.0, 0.0).is_none());

        ed.undo(false);
        assert_eq!(ed.doc.state.objects[0].angle, 0.0, "undo turns it back");
    }

    #[test]
    fn shift_turns_in_steps_and_a_double_click_stands_it_straight() {
        let mut ed = bar();
        let h = handle(&ed, Handle::Rotate);
        let shift = Mods { shift: true, ..Mods::default() };
        let (a, b) = (ed.to_scene(h), ed.to_scene((260.0, 100.0)));
        ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, shift);
        ed.input(Input::Move { x: b.0, y: b.1 }, shift);
        ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, shift);
        let angle = ed.doc.state.objects[0].angle;
        assert!(angle > 0.0 && (angle / 15.0).fract() == 0.0, "{angle} is a multiple of 15");

        let h = ed.to_scene(handle(&ed, Handle::Rotate));
        click_scene(&mut ed, h, Mods::default());
        click_scene(&mut ed, h, Mods::default());
        assert_eq!(ed.doc.state.objects[0].angle, 0.0);
    }

    #[test]
    fn resizing_a_turned_box_keeps_the_far_side_in_place() {
        let mut ed = bar();
        ed.doc.state.objects[0].angle = 90.0;
        // Turned a quarter: the box's right edge now faces down; its left
        // edge (held still) is at the top, y = 100.
        let o = &ed.doc.state.objects[0];
        let top = o.world((150.0, 150.0));
        let right = handle(&ed, Handle::Box(1, 0));
        assert!((right.0 - 200.0).abs() < 1e-6 && (right.1 - 200.0).abs() < 1e-6, "{right:?}");
        press_drag(&mut ed, right, (200.0, 230.0));
        let o = &ed.doc.state.objects[0];
        let top2 = o.world(match o.shape {
            Shape::Rect { r, .. } => (r.x, r.center().1),
            _ => unreachable!(),
        });
        assert!((top.0 - top2.0).abs() < 1e-6 && (top.1 - top2.1).abs() < 1e-6, "{top:?} → {top2:?}");
        assert!(ink(&ed, (200.0, 225.0)), "it grew downwards, as it looks");
    }

    #[test]
    fn only_boxes_pictures_clones_emoji_and_plain_text_turn() {
        let mut ed = editor();
        for (tool, a, b) in [(Tool::Arrow, (10.0, 10.0), (90.0, 40.0)), (Tool::Counter, (150.0, 50.0), (150.0, 50.0)), (Tool::Pixelate, (200.0, 10.0), (260.0, 60.0))] {
            ed.set_tool(tool);
            press_drag(&mut ed, a, b);
        }
        ed.set_tool(Tool::Select);
        for i in 0..ed.doc.state.objects.len() {
            ed.selected = Some(i);
            assert!(!ed.handles_of(i).iter().any(|(h, _)| *h == Handle::Rotate), "object {i} has no turning handle");
        }
        ed.set_tool(Tool::Clone);
        press_drag(&mut ed, (10.0, 200.0), (60.0, 250.0));
        let i = ed.doc.state.objects.len() - 1;
        assert!(ed.handles_of(i).iter().any(|(h, _)| *h == Handle::Rotate), "a clone turns");

        ed.set_tool(Tool::Text);
        click(&mut ed, (100.0, 120.0));
        for ch in "Hi".chars() {
            ed.key(Keysym::from_char(ch), Some(ch.to_string()), Mods::default());
        }
        ed.commit_text();
        let i = ed.doc.state.objects.len() - 1;
        ed.selected = Some(i);
        assert!(ed.handles_of(i).iter().any(|(h, _)| *h == Handle::Rotate), "plain text turns");
    }

    #[test]
    fn turned_text_drops_the_blend_in_effects() {
        let mut ed = editor();
        let look = crate::config::TextLook { snap: true, noise: 5, ..Default::default() };
        let mut o = ed.new_object(Shape::Text { pos: (100.0, 100.0), text: "Hello".into(), bubble: None, look });
        o.angle = 90.0;
        ed.doc.state.objects.push(o);
        let out = ed.doc.flatten().unwrap();
        // Turned a quarter around its start, the word runs down, not right.
        let column = (100..160).any(|y| out.pixel(90, y).unwrap().alpha() > 0);
        let row = (100..160).any(|x| out.pixel(x, 108).unwrap().alpha() > 0);
        assert!(column && !row);
    }
}

mod fresh_marks {
    use super::*;
    use crate::ui::Keysym;

    /// After drawing, the colour buttons and the size keys restyle the mark
    /// just made, with the tool still in hand; Esc lets go of it.
    #[test]
    fn the_mark_just_made_takes_colour_and_size() {
        let none = Mods::default();
        let marks: [(char, &str); 6] = [('r', ""), ('e', ""), ('a', ""), ('n', ""), ('t', "Hi"), ('s', "Hi")];
        for (key, typed) in marks {
            let mut ed = editor();
            ed.key(Keysym::from_char(key), None, none);
            press_drag(&mut ed, (100.0, 100.0), if typed.is_empty() && key != 'n' { (220.0, 180.0) } else { (100.0, 100.0) });
            for ch in typed.chars() {
                ed.key(Keysym::from_char(ch), Some(ch.to_string()), none);
            }
            if !typed.is_empty() {
                ed.key(Keysym::Escape, None, none); // finishes typing; the text stays selected
            }
            assert_eq!(ed.selected, Some(0), "'{key}': the new mark is selected");
            assert_eq!(ed.tool, Tool::for_shape(&ed.doc.state.objects[0].shape), "'{key}': the tool stays");
            let size = ed.doc.state.objects[0].size;
            ed.set_color(4);
            ed.key(Keysym::bracketright, None, none);
            let o = &ed.doc.state.objects[0];
            assert_eq!(o.color, ed.current_color().color(), "'{key}': recoloured");
            assert!(o.size > size, "'{key}': grown");

            ed.key(Keysym::Escape, None, none);
            assert_eq!(ed.selected, None, "'{key}': a second Esc lets go");
            ed.set_color(1);
            assert_ne!(ed.doc.state.objects[0].color, ed.current_color().color(), "'{key}': then the colour is for the next mark");
        }
    }

    #[test]
    fn a_freehand_stroke_stays_unselected() {
        let mut ed = editor();
        ed.key(Keysym::p, None, Mods::default());
        press_drag(&mut ed, (100.0, 100.0), (150.0, 130.0));
        assert_eq!(ed.selected, None, "the next stroke may start on this one");
    }
}

mod text_handles {
    use super::*;
    use crate::editor::doc::Handle;
    use crate::ui::Keysym;

    /// "Hello" typed at (100, 100) and finished: selected, with the text tool.
    fn hello() -> Editor {
        let mut ed = editor();
        ed.set_tool(Tool::Text);
        click(&mut ed, (100.0, 100.0));
        for ch in "Hello".chars() {
            ed.key(Keysym::from_char(ch), Some(ch.to_string()), Mods::default());
        }
        ed.key(Keysym::Escape, None, Mods::default());
        ed
    }

    fn corner(ed: &Editor, sx: i8, sy: i8) -> Pt {
        ed.handles_of(0).into_iter().find(|(h, _)| *h == Handle::Box(sx, sy)).map(|(_, p)| p).expect("a corner handle")
    }

    #[test]
    fn a_corner_scales_the_text_and_the_opposite_corner_stays() {
        let mut ed = hello();
        assert_eq!(ed.handles_of(0).iter().filter(|(h, _)| matches!(h, Handle::Box(..))).count(), 4, "four corners, no edges");
        let size = ed.doc.state.objects[0].size;
        let r0 = ed.doc.state.objects[0].text_area().unwrap();
        let br = corner(&ed, 1, 1);
        press_drag(&mut ed, br, (br.0 + r0.w, br.1 + r0.h));
        let o = &ed.doc.state.objects[0];
        assert!((o.size / size - 2.0).abs() < 0.05, "twice the size: {size} → {}", o.size);
        let r = o.text_area().unwrap();
        assert!((r.x - r0.x).abs() < 0.5 && (r.y - r0.y).abs() < 0.5, "top-left held: {r0:?} → {r:?}");
        assert_eq!(ed.doc.state.objects.len(), 1, "dragging a corner writes no new text");

        ed.undo(false);
        assert_eq!(ed.doc.state.objects[0].size, size, "undo scales it back");
    }

    #[test]
    fn a_turned_text_scales_round_its_held_corner() {
        let mut ed = hello();
        ed.doc.state.objects[0].angle = 90.0;
        let o = &ed.doc.state.objects[0];
        let r0 = o.text_area().unwrap();
        let held = o.world((r0.x, r0.y));
        let br = corner(&ed, 1, 1);
        // Turned a quarter, the text's bottom-right points down and left.
        press_drag(&mut ed, br, (br.0 - r0.h, br.1 + r0.w));
        let o = &ed.doc.state.objects[0];
        let r = o.text_area().unwrap();
        let now = o.world((r.x, r.y));
        assert!(o.size > 40.0, "grew: {}", o.size);
        assert!((now.0 - held.0).abs() < 0.5 && (now.1 - held.1).abs() < 0.5, "{held:?} → {now:?}");
    }
}

mod hints {
    use super::*;
    use crate::ui::{Button, Keysym};

    #[test]
    fn the_hint_follows_the_tool_the_mark_and_the_typing() {
        let mut ed = editor();
        assert!(Tool::ALL.iter().all(|t| !t.hint().is_empty()), "every tool has a hint");
        ed.set_tool(Tool::Arrow);
        assert!(ed.hint_now().is_some_and(|(t, a)| t.contains("45°") && a == 1.0), "the arrow tool's hint, fully shown");
        press_drag(&mut ed, (50.0, 50.0), (150.0, 90.0));
        let (t, _) = ed.hint_now().unwrap();
        assert!(t.contains("Esc: let go") && !t.contains("turn"), "an arrow just drawn: {t}");
        ed.set_tool(Tool::Rect);
        press_drag(&mut ed, (50.0, 150.0), (150.0, 190.0));
        assert!(ed.hint_now().unwrap().0.contains("turn"), "a rectangle turns");
        ed.set_tool(Tool::Text);
        click(&mut ed, (250.0, 100.0));
        assert!(ed.hint_now().unwrap().0.contains("Ctrl+Enter"), "typing");
    }

    #[test]
    fn hints_fade_and_can_be_called_back_even_when_off() {
        let mut ed = editor();
        ed.set_tool(Tool::Crop);
        assert!(ed.hint_now().is_some());
        ed.hint.as_mut().unwrap().1 -= HINT_FOR - HINT_FADE / 2;
        let (_, a) = ed.hint_now().unwrap();
        assert!((a - 0.5).abs() < 0.05, "half faded: {a}");
        ed.hint.as_mut().unwrap().1 -= HINT_FADE;
        assert!(ed.hint_now().is_none(), "gone");

        click(&mut ed, (300.0, 300.0));
        assert!(ed.hint_now().is_some_and(|(_, a)| a == 1.0), "a click brings it back");
        ed.input(Input::Press { x: 300.0, y: 300.0, button: Button::Left }, Mods::default());
        ed.input(Input::Move { x: 360.0, y: 340.0 }, Mods::default());
        assert!(ed.hint_now().is_none(), "hidden while dragging");
        ed.input(Input::Release { x: 360.0, y: 340.0, button: Button::Left }, Mods::default());
        assert!(ed.hint_now().is_some(), "back after the drag");
        ed.hint.as_mut().unwrap().1 -= HINT_FOR;
        ed.input(Input::Scroll { x: 300.0, y: 300.0, steps: -1.0 }, Mods::default());
        assert!(ed.hint_now().is_some(), "a scroll brings it back");

        ed.hints = false;
        ed.set_tool(Tool::Pencil);
        assert!(ed.hint_now().is_none(), "off: no hint by itself");
        ed.key(Keysym::question, Some("?".into()), Mods::default());
        assert!(ed.hint_now().is_some_and(|(t, _)| t.contains("straight")), "? calls it back");
    }
}

mod crop_applies {
    use super::*;
    use crate::ui::{Keysym, Scene, View};

    /// The window's colour at image point `p`, as the user sees it.
    fn seen(ed: &mut Editor, p: Pt) -> [u8; 4] {
        let mut px = tiny_skia::Pixmap::new(1280, 860).unwrap();
        ed.draw(&mut px.as_mut(), &View { scale: 1.0, size: (1280.0, 860.0), ..View::default() });
        let (x, y) = ed.to_scene(p);
        let c = px.pixel(x as u32, y as u32).unwrap().demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    fn white_editor() -> Editor {
        let _ = editor(); // settings go to the private folder
        let mut img = tiny_skia::Pixmap::new(400, 300).unwrap();
        img.fill(tiny_skia::Color::WHITE);
        let mut ed = Editor::new(img, 1.0, None, &crate::config::Config::default());
        ed.resized(1280.0, 860.0);
        ed
    }

    #[test]
    fn enter_applies_the_crop_and_returns_to_the_tool_before() {
        let mut ed = white_editor();
        ed.set_tool(Tool::Arrow);
        ed.set_tool(Tool::Crop);
        press_drag(&mut ed, (100.0, 50.0), (300.0, 250.0));
        let white = [255, 255, 255, 255];
        let bg = crate::ui::paint::WINDOW_BG.to_color_u8();
        let bg = [bg.red(), bg.green(), bg.blue(), 255];
        let dimmed = seen(&mut ed, (50.0, 150.0));
        assert!(dimmed != bg && dimmed != white, "while cropping, outside the crop is dimmed: {dimmed:?}");

        ed.key(Keysym::Return, None, Mods::default());
        assert_eq!(ed.tool, Tool::Arrow, "back to the arrow tool");
        assert_eq!(ed.doc.state.crop.map(|c| (c.w, c.h)), Some((200.0, 200.0)), "the crop stays");
        assert_eq!(seen(&mut ed, (50.0, 150.0)), bg, "outside the crop: hidden");
        assert_eq!(seen(&mut ed, (200.0, 150.0)), white);
        let (c, a) = (ed.to_scene((200.0, 150.0)), ed.canvas_area().center());
        assert!((c.0 - a.0).abs() < 1.0 && (c.1 - a.1).abs() < 1.0, "the view centres the crop");

        ed.set_tool(Tool::Crop);
        assert_eq!(seen(&mut ed, (50.0, 150.0)), dimmed, "the crop tool shows it all again");
    }
}
