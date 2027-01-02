use super::*;

impl Canvas<'_> {
    /// The picture `id` in a square of `side` pixels.
    fn bitmap(&self, id: &str, side: u32) -> Option<ID2D1Bitmap> {
        let held = self.pictures.borrow();
        if let Some(held) = held.iter().find(|(i, s, _)| i == id && *s == side) {
            return held.2.clone();
        }
        drop(held);
        let load = || {
            let file = self
                .painter
                .pictures_dir
                .as_ref()?
                .join(format!("{id}.png"));
            let png = std::fs::read(file).ok()?;
            let wic = &self.painter.wic;
            if wic.get().is_none() {
                let _ = wic.set(imaging().ok()?);
            }
            let source = picture_source(wic.get()?, &png, side).ok()?;
            // SAFETY: the source and `png` are alive; the bitmap takes a copy.
            unsafe { self.target.CreateBitmapFromWicBitmap(&source, None) }.ok()
        };
        let bitmap = load();
        if bitmap.is_none() {
            tracing::warn!("icon picture missing");
        }
        self.pictures
            .borrow_mut()
            .push((id.to_owned(), side, bitmap.clone()));
        bitmap
    }

    /// Draws the picture `id` as it is, centred on `(x, y)`. False when it cannot be read.
    fn picture(
        &self,
        id: &str,
        (x, y): (f32, f32),
        side: f32,
        opacity: f32,
        local: Matrix,
    ) -> bool {
        let k = self.scale;
        let pixels = (side * PICTURE_GROW * k).round().max(1.0);
        let Some(bitmap) = self.bitmap(id, pixels as u32) else {
            return false;
        };
        // On whole pixels, so that it stays sharp.
        let snap = |v: f32| (v * k - pixels / 2.0).round() / k;
        let (left, top) = (snap(x), snap(y));
        let rect = D2D_RECT_F {
            left,
            top,
            right: left + pixels / k,
            bottom: top + pixels / k,
        };
        self.transform(local);
        // SAFETY: drawing on our own target.
        unsafe {
            self.target.DrawBitmap(
                &bitmap,
                Some(&rect),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        };
        true
    }

    pub(super) fn transform(&self, local: Matrix) {
        let [m11, m12, m21, m22, dx, dy] = chain(local, self.base);
        let mut m = D2D1_LAYER_PARAMETERS::default().maskTransform;
        (m.m11, m.m12, m.m21, m.m22, m.m31, m.m32) = (m11, m12, m21, m22, dx, dy);
        // SAFETY: the matrix outlives the call.
        unsafe { self.target.SetTransform(&m) };
    }

    pub(super) fn colour(&self, colour: D2D1_COLOR_F, opacity: f32) -> &ID2D1SolidColorBrush {
        let colour = D2D1_COLOR_F {
            a: colour.a * opacity,
            ..colour
        };
        // SAFETY: the colour outlives the call.
        unsafe { self.brush.SetColor(&colour) };
        &self.brush
    }

    pub(super) fn disc(&self, r: f64, colour: D2D1_COLOR_F) {
        let ellipse = circle(C as f32, C as f32, r as f32);
        // SAFETY: drawing on our own target.
        unsafe { self.target.FillEllipse(&ellipse, self.colour(colour, 1.0)) };
    }

    pub(super) fn ring(&self, r: f64, width: f32, colour: D2D1_COLOR_F, opacity: f32) {
        let ellipse = circle(C as f32, C as f32, r as f32);
        // SAFETY: drawing on our own target.
        unsafe {
            self.target
                .DrawEllipse(&ellipse, self.colour(colour, opacity), width, None);
        }
    }

    /// The hold and progress ring, filled clockwise from the top.
    pub(super) fn arc(&self, fraction: f32, colour: D2D1_COLOR_F) -> Result<()> {
        let r = look::ARC;
        if fraction >= 0.999 {
            self.ring(r, 5.0, colour, 1.0);
        } else if fraction > 0.0 {
            let to = f64::from(fraction) * 360.0;
            let path = self.path(|sink| {
                // SAFETY: a figure is begun before segments are added to it, and ended.
                unsafe {
                    sink.BeginFigure(point_of!(pt(r, 0.0)), D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddArc(&arc(pt(r, to), r as f32, true, to > 180.0));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
            })?;
            // SAFETY: drawing on our own target.
            unsafe {
                self.target
                    .DrawGeometry(&path, self.colour(colour, 1.0), 5.0, None);
            }
        }
        Ok(())
    }

    pub(super) fn path(
        &self,
        build: impl FnOnce(&windows::Win32::Graphics::Direct2D::ID2D1GeometrySink),
    ) -> Result<ID2D1PathGeometry> {
        // SAFETY: a new geometry is opened once, built and closed.
        unsafe {
            let path = self.painter.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            build(&sink);
            sink.Close()?;
            Ok(path)
        }
    }

    /// `text` with its baseline at `y`, centred on `x`, as SVG's `text-anchor: middle`.
    /// The layout of a line of the wheel font, its width and its baseline. Kept once made.
    pub(super) fn label(
        &mut self,
        text: &str,
        font: f32,
        medium: bool,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        let key = (text.to_owned(), font.to_bits(), medium);
        if let Some(label) = self.painter.labels.get(&key) {
            return Ok(label.clone());
        }
        let layout = self
            .painter
            .layout(&plain(text), false, font, medium, 1000.0)?;
        let (width, baseline) = measure(&layout)?;
        let label = (layout, width, baseline);
        self.painter.labels.insert(key, label.clone());
        Ok(label)
    }

    pub(super) fn text(
        &mut self,
        text: &str,
        (x, y): (f32, f32),
        font: f32,
        medium: bool,
        colour: D2D1_COLOR_F,
        opacity: f32,
    ) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let (layout, width, baseline) = self.label(text, font, medium)?;
        // SAFETY: drawing on our own target.
        unsafe {
            self.target.DrawTextLayout(
                point!(x - width / 2.0, y - baseline),
                &layout,
                self.colour(colour, opacity),
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }

    /// The icon `name`, `side` wide, centred on `(x, y)`.
    pub(super) fn icon(
        &mut self,
        name: &str,
        (x, y): (f32, f32),
        side: f32,
        colour: D2D1_COLOR_F,
        opacity: f32,
        local: Matrix,
    ) -> Result<()> {
        // A picture comes with the icon that stands in for it: "auto:0123456789abcdef|Globe".
        let (name, stand_in) = name.split_once('|').unwrap_or((name, "lib:app-window"));
        let name = match picture_icon::id(name) {
            Some(id) if self.picture(id, (x, y), side, opacity, local) => return Ok(()),
            Some(_) => stand_in,
            None => name,
        };
        let k = side / 24.0;
        self.transform(chain(
            [k, 0.0, 0.0, k, x - side / 2.0, y - side / 2.0],
            local,
        ));
        let pixels = side * self.scale;
        // A missing name, or a damaged own icon, is drawn as the circle.
        if !self.stored(name, pixels, colour, opacity)? {
            self.stored("lib:circle", pixels, colour, opacity)?;
        }
        self.transform(local);
        Ok(())
    }

    fn sector(
        &mut self,
        drawn: &Drawn<'_>,
        colours: &Colours,
        opacity: f32,
        lit: f32,
        (local, upright): (Matrix, Matrix),
    ) -> Result<()> {
        self.transform(local);
        let shape = sector(drawn.r.0, drawn.r.1, drawn.a.0, drawn.a.1, drawn.gap);
        let body = self.path(|sink| {
            // SAFETY: a figure is begun before segments are added to it, and ended.
            unsafe {
                sink.BeginFigure(point_of!(shape.outer.start), D2D1_FIGURE_BEGIN_FILLED);
                add_arc(sink, &shape.outer, true);
                sink.AddLine(point_of!(shape.inner.start));
                add_arc(sink, &shape.inner, false);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        })?;
        let look_colours = shared(colours);
        let Some(item) = drawn.item else {
            if self.part == CONTENT {
                return Ok(());
            }
            let edge = d2d(look::empty_edge(&look_colours));
            // SAFETY: drawing on our own target.
            unsafe {
                self.target
                    .FillGeometry(&body, self.colour(colours.disc, opacity), None);
                self.target
                    .DrawGeometry(&body, self.colour(edge, opacity), 1.0, None);
            }
            return Ok(());
        };
        let style = look::style(drawn, item, &look_colours, lit);
        let (fill, edge, ink) = (d2d(style.fill), d2d(style.edge), d2d(style.ink));
        let name = d2d(style.name);
        let off = item.off.is_some();
        let rim = self.path(|sink| {
            // SAFETY: as above.
            unsafe {
                sink.BeginFigure(point_of!(shape.rim.start), D2D1_FIGURE_BEGIN_FILLED);
                add_arc(sink, &shape.rim, true);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
        })?;
        let width = style.width;
        // SAFETY: drawing on our own target.
        if self.part != CONTENT {
            unsafe {
                self.target
                    .FillGeometry(&body, self.colour(fill, opacity), None);
            }
        }
        if self.part != CONTENT {
            unsafe {
                // A contrast theme outlines the whole sector as well.
                if let Some(outline) = style.outline {
                    self.target
                        .DrawGeometry(&body, self.colour(d2d(outline), opacity), 1.0, None);
                }
                self.target
                    .DrawGeometry(&rim, self.colour(edge, opacity), width, None);
            }
        }
        if self.part == BODY {
            return Ok(());
        }
        // An empty place of the settings' picture: a plus, and no words.
        if item.icon == "+" {
            let (x, y) = pt((drawn.r.0 + drawn.r.1) / 2.0, (drawn.a.0 + drawn.a.1) / 2.0);
            return self.text("+", (x as f32, y as f32), 22.0, false, ink, opacity);
        }
        // A picture keeps its own colours, so it is faded instead.
        let faded = if off { opacity * 0.5 } else { opacity };
        let turned = [drawn.a.0, drawn.a.1, drawn.r.1].map(f64::to_bits);
        let key = (item.label.clone(), turned);
        let place = match self.painter.places.get(&key) {
            Some(place) => place.clone(),
            None => {
                let sizes = self.painter.look.sizes();
                let place = Rc::new(place_sized(drawn, item, sizes, &mut |text, font| {
                    // A text that cannot be laid out is taken to be as wide as the wheel font
                    // makes it.
                    self.label(text, font as f32, false)
                        .map_or_else(|_| text_width(text, font), |(_, width, _)| width.into())
                }));
                self.painter.places.insert(key, place.clone());
                place
            }
        };
        self.transform(upright);
        self.icon(
            &item.icon,
            (place.x, place.icon_y),
            place.icon,
            ink,
            if item.icon.contains(':') {
                faded
            } else {
                opacity
            },
            upright,
        )?;
        self.text(
            &place.label,
            (place.text_x, place.text_y),
            place.font,
            false,
            name,
            opacity,
        )?;
        self.text(
            &place.more,
            (place.text_x, place.text_y + place.line),
            place.font,
            false,
            name,
            opacity,
        )
    }
}

/// The pages and rings, from the oldest to the newest.
pub(super) fn menu(
    canvas: &mut Canvas<'_>,
    state: &State,
    pose: &Pose,
    colours: &Colours,
) -> Result<()> {
    let still = STILL;
    for old in pose.old.iter().flatten() {
        let Some(set) = state.model.as_ref().and_then(|m| m.sets.get(old.set)) else {
            continue;
        };
        let items: Vec<_> = set.slots.iter().map(Option::as_ref).collect();
        let local = about_centre(1.0, old.angle);
        for drawn in slot_sectors(&items, old.ring, None) {
            let lit = if drawn.selected { 1.0 } else { 0.0 };
            canvas.sector(&drawn, colours, old.opacity, lit, (local, local))?;
        }
        if let Some(ring) = old.ring {
            for drawn in ring_sectors(&items, ring, None, None) {
                canvas.sector(&drawn, colours, old.opacity, 0.0, (local, local))?;
            }
        }
    }
    let (angle, opacity) = pose.page;
    let local = about_centre(1.0, angle);
    let (slots, kids) = sectors(state);
    // While items slide, every body is drawn before any content, so that none hides another's.
    let sliding = canvas.shift.iter().any(|&s| s != (0.0, 0.0));
    let parts: &[u8] = if sliding { &[BODY, CONTENT] } else { &[ALL] };
    for &part in parts {
        canvas.part = part;
        for (i, drawn) in slots.iter().enumerate() {
            // The slot of an open ring stays lit whatever the highlight does.
            let lit = if state.ring == Some(i) {
                1.0
            } else {
                lit(drawn, Lit::Slot(i), pose)
            };
            let (dx, dy) = canvas.shift.get(i).copied().unwrap_or_default();
            let upright = chain([1.0, 0.0, 0.0, 1.0, dx, dy], local);
            canvas.sector(drawn, colours, opacity, lit, (local, upright))?;
        }
    }
    canvas.part = ALL;
    canvas.transform(local);
    if colours.contrast.is_none() {
        for i in 1..=8 {
            let r = HUB + ((R - HUB) * f64::from(i)) / 9.0;
            canvas.ring(r, 1.0, colours.groove, opacity);
        }
    }
    let items: Vec<_> = shown(state)
        .iter()
        .map(|s| s.as_ref().map(|s| s.item))
        .collect();
    if let Some((slot, out)) = pose.closing {
        let going = ring_sectors(&items, slot, None, None);
        fan(
            canvas,
            &going,
            slot_angle(slot, items.len()),
            (out, out),
            None,
            colours,
        )?;
    }
    if let Some(ring) = state.ring {
        // The options of a child come out of it, a ring out of its slot.
        let from = match (state.sub, kids.first()) {
            (Some(_), Some(anchor)) => (anchor.a.0 + anchor.a.1) / 2.0,
            _ => slot_angle(ring, items.len()),
        };
        let seen = opacity * (0.35 + 0.65 * pose.ring);
        for &part in parts {
            canvas.part = part;
            fan(canvas, &kids, from, (pose.ring, seen), Some(pose), colours)?;
        }
        canvas.part = ALL;
    }
    canvas.transform(still);
    Ok(())
}

/// A ring that is `out` of the way out of its slot: it turns about the middle of the wheel from
/// the slot's angle and grows to its full radius. Icons and labels stay upright.
fn fan(
    canvas: &mut Canvas<'_>,
    kids: &[Drawn<'_>],
    from: f64,
    (out, opacity): (f32, f32),
    pose: Option<&Pose>,
    colours: &Colours,
) -> Result<()> {
    for (i, drawn) in kids.iter().enumerate() {
        let (local, upright) = look::fan_turn(drawn, from, out);
        // A ring on its way back has nothing that slides.
        let (dx, dy) = pose
            .and_then(|_| canvas.shift.get(SLOTS + i).copied())
            .unwrap_or_default();
        let upright = chain([1.0, 0.0, 0.0, 1.0, dx, dy], upright);
        // The child whose options are showing stays lit, as the slot of a ring does.
        let lit = pose.map_or(0.0, |pose| {
            if drawn.anchor {
                1.0
            } else {
                lit(drawn, Lit::Child(i), pose)
            }
        });
        canvas.sector(drawn, colours, opacity, lit, (local, upright))?;
    }
    Ok(())
}

/// A rectangle whose two ends are half circles. As wide as high, it is a circle.
pub(super) fn pill(x: f32, y: f32, half_width: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x - half_width,
            top: y - r,
            right: x + half_width,
            bottom: y + r,
        },
        radiusX: r,
        radiusY: r,
    }
}

fn circle(x: f32, y: f32, r: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: point!(x, y),
        radiusX: r,
        radiusY: r,
    }
}

/// An arc of a sector. One over half a turn goes in two halves: Direct2D finds the middle from the
/// two ends, which all but meet when one item fills the ring, and can put it in the wrong place.
fn add_arc(sink: &windows::Win32::Graphics::Direct2D::ID2D1GeometrySink, a: &Arc, clockwise: bool) {
    let r = a.r as f32;
    let half = a.large.then(|| pt(a.r, (a.from + a.to) / 2.0));
    for end in half.into_iter().chain([a.end]) {
        // SAFETY: the caller has begun a figure on this sink.
        unsafe { sink.AddArc(&arc(end, r, clockwise, false)) };
    }
}

fn arc((x, y): (f64, f64), r: f32, clockwise: bool, large: bool) -> D2D1_ARC_SEGMENT {
    D2D1_ARC_SEGMENT {
        point: point!(x, y),
        size: D2D_SIZE_F {
            width: r,
            height: r,
        },
        rotationAngle: 0.0,
        sweepDirection: if clockwise {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        },
        arcSize: if large {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        },
    }
}

pub(super) fn trace(
    sink: &windows::Win32::Graphics::Direct2D::ID2D1GeometrySink,
    segments: &[Segment],
) {
    let mut open = false;
    for segment in segments {
        // SAFETY: a figure is begun before segments are added to it, and ended. Path data always
        // starts with a move.
        unsafe {
            match *segment {
                Segment::Move(x, y) => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(point!(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                Segment::Line(x, y) if open => sink.AddLine(point!(x, y)),
                Segment::Cubic(c) if open => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: point!(c[0], c[1]),
                    point2: point!(c[2], c[3]),
                    point3: point!(c[4], c[5]),
                }),
                Segment::Arc {
                    r,
                    rotation,
                    large,
                    sweep,
                    to,
                } if open => {
                    let mut segment = arc((to.0.into(), to.1.into()), r.0, sweep, large);
                    segment.size.height = r.1;
                    segment.rotationAngle = rotation;
                    sink.AddArc(&segment);
                }
                Segment::Close if open => {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
                _ => {}
            }
        }
    }
    if open {
        // SAFETY: the figure is open.
        unsafe { sink.EndFigure(D2D1_FIGURE_END_OPEN) };
    }
}

/// The width of a one-line layout and the distance from its top to its baseline.
pub(super) fn measure(layout: &IDWriteTextLayout) -> Result<(f32, f32)> {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    let mut lines = [DWRITE_LINE_METRICS::default()];
    let mut count = 0;
    // SAFETY: plain COM calls with valid out pointers. A second line would only make the second
    // call fail, and one is asked for.
    unsafe {
        layout.GetMetrics(&mut metrics)?;
        layout.GetLineMetrics(Some(&mut lines), &mut count)?;
    }
    Ok((metrics.widthIncludingTrailingWhitespace, lines[0].baseline))
}
