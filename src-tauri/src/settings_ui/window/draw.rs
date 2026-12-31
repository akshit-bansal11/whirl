//! What the window draws itself: the wheel, the icons, the check boxes and the colours.

use super::*;
use whirl_core::config::WHEEL_SIZE;
use whirl_core::view::{Context, Mode, config_session};

/// Redraws the wheel if what it shows has changed.
pub(super) fn draw_wheel_again(win: &Win, state: &State) {
    let Ok(mut art) = win.art.try_borrow_mut() else {
        return;
    };
    let art = &mut *art;
    let Some(model) = state.session.model().filter(|m| m.page == Page::Wheels) else {
        art.wheel = None;
        art.since = None;
        return;
    };
    let drag = win.drag.get().filter(|d| d.moving);
    let over = drag.and_then(|d| match d.over {
        Some(Target::Spot(spot)) => Some(spot),
        _ => None,
    });
    let picture = wheel::picture_of(model, over);
    let side = u32::try_from(client(state.top.canvas).right).unwrap_or(0);
    if side == 0
        || art
            .wheel
            .as_ref()
            .is_some_and(|(drawn, s)| *drawn == picture && s.size == side)
    {
        return;
    }
    let Some(painter) = painter(&mut art.painter) else {
        return;
    };
    // Items that move slide from where they are now, so a new move can interrupt one.
    let moved = art.wheel.as_ref().and_then(|(drawn, s)| {
        (s.size == side && (drawn.model != picture.model || drawn.ring != picture.ring)).then(
            || {
                let now = slide::scaled(&art.slide, 1.0 - progress(art.since));
                let shift = slide::between(drawn, &now, &picture);
                (shift, picture.ring.is_some() && drawn.ring != picture.ring)
            },
        )
    });
    let kept = art.wheel.take().map(|(_, surface)| surface);
    let surface = match kept.filter(|s| s.size == side) {
        Some(surface) => surface,
        None => match painter.surface(side) {
            Ok(surface) => surface,
            Err(e) => return tracing::warn!("no picture of the wheel: {e}"),
        },
    };
    art.wheel = Some((picture, surface));
    match moved {
        Some((shift, opening)) if drag.is_none() && animations() => {
            (art.slide, art.opening) = (shift, opening);
            art.since = Some(std::time::Instant::now());
            start_timer(win, ANIMATION_TIMER, 15);
        }
        // A selection is shown at once.
        Some(_) => art.since = None,
        None => {}
    }
    render(win, art);
}

/// Draws the preview of the General page, if it is on screen. Its side stands for the largest
/// wheel, so the wheel size is seen too.
pub(super) fn draw_preview(win: &Win, state: &State) {
    let Ok(mut art) = win.art.try_borrow_mut() else {
        return;
    };
    let at = state
        .panel
        .items
        .iter()
        .position(|item| matches!(item, Item::Preview));
    let control = at.and_then(|at| state.panel.controls.get(at));
    let Some((control, model)) = control.zip(state.session.model()) else {
        art.preview = None;
        return;
    };
    let config = model.config();
    let look = config.look();
    let side = client(control.window).right * i32::from(look.wheel_size);
    let Ok(side) = u32::try_from(side / i32::from(WHEEL_SIZE.1)) else {
        return;
    };
    if side == 0 {
        return;
    }
    let kept = art.preview.take().map(|(painter, _)| painter);
    let Some(mut painter) = kept.or_else(|| {
        Painter::new()
            .map_err(|e| tracing::warn!("no painter: {e}"))
            .ok()
    }) else {
        return;
    };
    painter.set_look(&look);
    let colours = if win.look.contrast {
        Colours::system()
    } else {
        Colours::slate()
    };
    let wheel = config_session(config, Context::Everyday, 0, Mode::Hotkey).model;
    match painter.preview(wheel, 0, None, side, &colours) {
        Ok(surface) => art.preview = Some((painter, surface)),
        Err(e) => tracing::warn!("no preview of the wheel: {e}"),
    }
    // SAFETY: our own control.
    let _ = unsafe { InvalidateRect(Some(control.window), None, false) };
}

pub fn paint_preview(window: HWND, preview: HWND) {
    let Some(win) = win(window) else {
        return;
    };
    let mut paint = PAINTSTRUCT::default();
    let area = client(preview);
    // SAFETY: between BeginPaint and EndPaint of our own control.
    unsafe {
        let dc = BeginPaint(preview, &mut paint);
        FillRect(dc, &area, win.look.card_brush);
        if let Ok(art) = win.art.try_borrow()
            && let Some((_, picture)) = &art.preview
        {
            let side = picture.size as i32;
            let middle = |across: i32| (across - side) / 2;
            canvas::blend(
                dc,
                picture,
                middle(area.right),
                middle(area.bottom),
                side,
                255,
            );
        }
        let _ = EndPaint(preview, &paint);
    }
}

/// How far the slide is, eased. 1 when nothing moves.
fn progress(since: Option<std::time::Instant>) -> f32 {
    since.map_or(1.0, |at| {
        let done = at.elapsed().as_secs_f32() * 1000.0 / ANIMATION_MS;
        if done >= 1.0 {
            1.0
        } else {
            crate::motion::ease_out(done)
        }
    })
}

/// Draws the wheel as it is at this moment.
fn render(win: &Win, art: &mut Art) {
    let done = progress(art.since);
    let Some((picture, surface)) = &art.wheel else {
        return;
    };
    let Some(painter) = art.painter.as_mut() else {
        return;
    };
    let colours = if win.look.contrast {
        Colours::system()
    } else {
        Colours::slate()
    };
    let mut frame = Frame::default();
    if art.opening {
        frame.pose.ring = done;
    }
    let shift = slide::scaled(&art.slide, 1.0 - done);
    if let Err(e) = painter.draw_shifted(surface, picture, frame, &colours, shift) {
        tracing::warn!("no picture of the wheel: {e}");
    }
}

impl Art {
    pub fn painter(&mut self) -> Option<&mut Painter> {
        painter(&mut self.painter)
    }
}

fn painter(kept: &mut Option<Painter>) -> Option<&mut Painter> {
    if kept.is_none() {
        *kept = Painter::new()
            .map_err(|e| tracing::warn!("no painter: {e}"))
            .ok();
    }
    kept.as_mut()
}

/// Whether Windows' animation effects are on.
fn animations() -> bool {
    let mut on = windows::core::BOOL::default();
    // SAFETY: the out value is as large as the call writes.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && on.as_bool()
}

/// The window's logical units as pixels, for a control of it.
pub fn scaled(window: HWND, value: i32) -> i32 {
    win(window).map_or(value, |win| win.look.px(value))
}

pub fn paint_canvas(window: HWND, canvas: HWND) {
    let Some(win) = win(window) else {
        return;
    };
    let mut paint = PAINTSTRUCT::default();
    let area = client(canvas);
    // SAFETY: between BeginPaint and EndPaint of our own control; what is made is deleted.
    unsafe {
        let screen = BeginPaint(canvas, &mut paint);
        // Drawn off screen first, so that a drag does not flicker.
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, area.right, area.bottom);
        let old = SelectObject(dc, bitmap.into());
        FillRect(dc, &area, win.look.background_brush);
        if let Ok(art) = win.art.try_borrow()
            && let Some((_, picture)) = &art.wheel
        {
            canvas::blend(dc, picture, 0, 0, area.right, 255);
            landing_mark(win, dc, area.right);
            if GetFocus() == canvas && win.look.contrast {
                let _ = DrawFocusRect(dc, &area);
            }
        }
        let _ = BitBlt(
            screen,
            0,
            0,
            area.right,
            area.bottom,
            Some(dc),
            0,
            0,
            SRCCOPY,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        let _ = EndPaint(canvas, &paint);
    }
}

pub fn paint_grid(window: HWND, list: HWND) {
    let Some(win) = win(window) else {
        return;
    };
    if let Ok(mut art) = win.art.try_borrow_mut()
        && let Some(painter) = painter(&mut art.painter)
    {
        grid::paint(list, &win.look, painter);
    }
}

pub(super) fn animate(win: &Win) {
    let done = {
        let Ok(mut art) = win.art.try_borrow_mut() else {
            return;
        };
        render(win, &mut art);
        let done = progress(art.since) >= 1.0;
        if done {
            art.since = None;
        }
        done
    };
    if done {
        // SAFETY: our own timer.
        let _ = unsafe { KillTimer(Some(win.window), ANIMATION_TIMER) };
    }
    if let Ok(state) = win.state.try_borrow() {
        // SAFETY: our own control.
        let _ = unsafe { InvalidateRect(Some(state.top.canvas), None, false) };
    }
}

/// The icon button: its item's icon, and the words that name it.
fn draw_icon_button(win: &Win, draw: &NMCUSTOMDRAW) {
    let look = &win.look;
    let (dc, mut area) = (draw.hdc, draw.rc);
    let name = win.state.try_borrow().ok().and_then(|state| {
        let model = state.session.model()?;
        model.face().map(|f| f.icon.to_owned())
    });
    let hot = draw.uItemState.0 & CDIS_HOT.0 != 0;
    // SAFETY: GDI calls on the DC we were given; what is made here is deleted here.
    unsafe {
        FillRect(dc, &area, look.card_brush);
        let edge = CreateSolidBrush(if hot { look.text } else { look.hint });
        FrameRect(dc, &area, edge);
        let _ = DeleteObject(edge.into());
        if let Some(name) = name
            && let Ok(mut art) = win.art.try_borrow_mut()
            && let Some(painter) = painter(&mut art.painter)
        {
            let side = look.px(28);
            if let Some(glyph) = canvas::glyph(painter, &name, side, look.text) {
                canvas::blend(
                    dc,
                    &glyph,
                    area.left + (area.right - area.left - side) / 2,
                    area.top + (area.bottom - area.top - side) / 2,
                    side,
                    255,
                );
            }
        }
        if draw.uItemState.0 & CDIS_FOCUS.0 != 0 {
            SetTextColor(dc, look.text);
            SetBkColor(dc, look.card);
            area.left += 3;
            area.top += 3;
            area.right -= 3;
            area.bottom -= 3;
            let _ = DrawFocusRect(dc, &area);
        }
    }
}

/// The box of a check box at the window's own scale: Windows draws it at the monitor's. And the
/// icon button.
pub(super) fn custom_draw(win: &Win, draw: &NMCUSTOMDRAW) -> bool {
    if draw.dwDrawStage != CDDS_PREPAINT || class_of(draw.hdr.hwndFrom) != "Button" {
        return false;
    }
    let style = style_of(draw.hdr.hwndFrom);
    // BS_MULTILINE marks the icon button.
    if style & 0x2000 != 0 {
        draw_icon_button(win, draw);
        return true;
    }
    if style & 0xf != BS_CHECK as isize || style & 0x1000 != 0 {
        // A push button, or a row of the left list: a check box that looks like a button.
        faces::paint(win, draw);
        return true;
    }
    let look = &win.look;
    let (dc, area) = (draw.hdc, draw.rc);
    let side = look.px(15);
    let top = area.top + (area.bottom - area.top - side) / 2;
    let square = RECT {
        left: area.left + look.px(1),
        top,
        right: area.left + look.px(1) + side,
        bottom: top + side,
    };
    let on = send(draw.hdr.hwndFrom, BM_GETCHECK, 0, 0) == 1;
    // SAFETY: GDI calls on the DC we were given; what is made here is deleted here.
    unsafe {
        FillRect(dc, &area, look.card_brush);
        if on {
            // Blue, as 0x00bbggrr.
            let fill = CreateSolidBrush(COLORREF(0x00ff_cd60));
            FillRect(dc, &square, fill);
            let _ = DeleteObject(fill.into());
            let pen = CreatePen(PS_SOLID, look.px(2), look.background);
            let old = SelectObject(dc, pen.into());
            let at = |x: i32, y: i32| (square.left + side * x / 15, square.top + side * y / 15);
            let (x, y) = at(3, 7);
            let _ = MoveToEx(dc, x, y, None);
            for (x, y) in [at(6, 10), at(12, 4)] {
                let _ = LineTo(dc, x, y);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(pen.into());
        } else {
            let edge = CreateSolidBrush(look.hint);
            FrameRect(dc, &square, edge);
            let _ = DeleteObject(edge.into());
        }
        if draw.uItemState.0 & CDIS_FOCUS.0 != 0 {
            SetTextColor(dc, look.text);
            SetBkColor(dc, look.card);
            let _ = DrawFocusRect(dc, &area);
        }
    }
    true
}

/// The colours of the controls, for the columns and the window alike.
pub(super) fn colours(win: &Win, parent: HWND, message: u32, dc: HDC, control: HWND) -> LRESULT {
    let look = &win.look;
    let in_panel = parent == win.panel;
    let class = class_of(control);
    // A read-only edit asks as if it were text.
    let field = message == WM_CTLCOLOREDIT || message == WM_CTLCOLORLISTBOX || class == "Edit";
    let card = field || in_panel;
    let text = if class == "Static" {
        // SAFETY: statics keep their kind there.
        match unsafe { GetWindowLongPtrW(control, GWLP_USERDATA) } {
            HINT => look.hint,
            ERROR => look.error,
            _ => look.text,
        }
    } else {
        look.text
    };
    // SAFETY: GDI calls on the DC we were given.
    unsafe {
        SetTextColor(dc, text);
        SetBkColor(dc, if card { look.card } else { look.background });
        SetBkMode(dc, TRANSPARENT);
    }
    let brush = if card {
        look.card_brush
    } else {
        look.background_brush
    };
    LRESULT(brush.0 as isize)
}

/// While something is dragged between two items, a line shows where it lands.
fn landing_mark(win: &Win, dc: HDC, side: i32) {
    let Some(over) = win.drag.get().filter(|d| d.moving).and_then(|d| d.over) else {
        return;
    };
    let line = win.state.try_borrow().ok().and_then(|state| {
        let model = state.session.model()?;
        wheel::mark(model, over)
    });
    let Some(line) = line else {
        return;
    };
    let unit = f64::from(side) / whirl_core::geometry::SIZE;
    let [from, to] = line.map(|(x, y)| ((x * unit) as i32, (y * unit) as i32));
    // SAFETY: GDI calls on the DC we were given; the pen is made and deleted here.
    unsafe {
        let pen = CreatePen(PS_SOLID, win.look.px(5), win.look.text);
        let old = SelectObject(dc, pen.into());
        let _ = MoveToEx(dc, from.0, from.1, None);
        let _ = LineTo(dc, to.0, to.1);
        SelectObject(dc, old);
        let _ = DeleteObject(pen.into());
    }
}
