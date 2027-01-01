//! The pictures of the wheel as the settings window edits it.

use std::path::PathBuf;

use whirl_app::look::rgb;
use whirl_app::settings_ui::drag::{Carried, Drag};
use whirl_app::settings_ui::form::{Model, Tile};
use whirl_app::settings_ui::wheel::Target;
use whirl_core::defaults::defaults;
use whirl_core::editor::{Dest, Spot};
use whirl_render::tiny_skia::{Color, Pixmap, PixmapPaint, Transform};
use whirl_render::{Colours, EditorWheel, Renderer};

/// A wheel of `count` items.
fn model(count: usize) -> Model {
    let mut config = defaults();
    config.sets[0].slots.clear();
    let mut model = Model::new(config);
    for at in 0..count {
        model.add(Tile::App, Dest::Before(Spot::Slot(at)));
    }
    model
}

/// A submenu of `count` items in the second of six.
fn submenu(count: usize) -> Model {
    let mut model = model(6);
    for at in 0..count {
        let to = if at == 0 {
            Dest::Into(Spot::Slot(1))
        } else {
            Dest::Before(Spot::Child(1, at))
        };
        model.add(Tile::Website, to);
    }
    model
}

/// Saved over the window's own colour, dark and light.
fn save(renderer: &mut Renderer, name: &str, model: &Model, drag: Option<&Drag>) {
    for side in [420, 840] {
        for (theme, under, ink) in [("dark", 0x14181f, 0xf2f4f8), ("light", 0xf4f5f7, 0x14181f)] {
            let mut wheel = EditorWheel::default();
            assert!(wheel.update(Some(model), drag, side, false));
            let scale = side as f32 / 420.0;
            let picture = wheel
                .picture(renderer, &Colours::slate(), rgb(ink), scale)
                .expect("picture");
            let mut out = Pixmap::new(side, side).expect("pixels");
            let c = rgb(under);
            out.fill(Color::from_rgba(c.r, c.g, c.b, 1.0).expect("colour"));
            let how = PixmapPaint::default();
            out.draw_pixmap(0, 0, picture.as_ref(), &how, Transform::identity(), None);
            let dir =
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures-portable");
            std::fs::create_dir_all(&dir).expect("folder");
            let scale = side / 420;
            out.save_png(dir.join(format!("editor-{name}-{theme}-{scale}x.png")))
                .expect("png");
        }
    }
}

#[test]
fn the_edited_wheel_is_drawn() {
    let mut renderer = Renderer::new();
    for count in [0, 1, 6, 10] {
        save(&mut renderer, &format!("{count}"), &model(count), None);
    }
    let mut open = submenu(10);
    open.select(Spot::Slot(1), false);
    open.select(Spot::Slot(1), true);
    open.select(Spot::Child(1, 2), false);
    save(&mut renderer, "submenu-10", &open, None);

    let mut third = submenu(3);
    for at in 0..3 {
        let to = if at == 0 {
            Dest::Into(Spot::Child(1, 1))
        } else {
            Dest::Before(Spot::Sub(1, 1, at))
        };
        third.add(Tile::Command, to);
    }
    third.select(Spot::Slot(1), false);
    third.select(Spot::Slot(1), true);
    third.select(Spot::Child(1, 1), true);
    save(&mut renderer, "third", &third, None);

    // A drag between the second item and the third.
    let mut drag = Drag::new(Carried::Item(Spot::Slot(4)), (0, 0));
    drag.moving = true;
    drag.over = Some(Target::Gap(Spot::Slot(2)));
    save(&mut renderer, "mark", &model(6), Some(&drag));
}

#[test]
fn no_wheel_is_kept_without_a_size_or_a_model() {
    let mut wheel = EditorWheel::default();
    assert!(!wheel.update(None, None, 420, true));
    assert!(!wheel.update(Some(&model(3)), None, 0, true));
    assert!(wheel.update(Some(&model(3)), None, 420, true));
    assert!(!wheel.moving());
}
