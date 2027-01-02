use super::*;

impl Win {
    pub(super) fn paint(&mut self) {
        self.dirty = false;
        let (width, height) = self.size;
        let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
            return;
        };
        let Some(pix) = Pixmap::new(w, h) else {
            return;
        };
        let typing = self.edit().is_some() && self.focused;
        if typing && self.blink_at.is_none() && self.typed_at.elapsed() < BLINKS_FOR {
            self.blink_at = Some(Instant::now() + BLINK);
        } else if !typing {
            self.blink_at = None;
        }
        let pal = if self.dark { DARK } else { LIGHT };
        let wheel = self.editing.wheel.picture(
            &mut self.renderer,
            &Colours::slate(),
            whirl_app::look::rgb(pal.text),
            self.scale,
        );
        self.next_frame();
        let icon = self
            .session
            .model()
            .and_then(Model::face)
            .map(|face| face.icon.to_owned());
        let part = |i: usize| Part {
            items: [&self.view.nav, &self.view.tray, &self.view.panel][i],
            column: &self.columns[i],
            widgets: &self.widgets[i],
            area: [self.frame.nav, self.frame.tray, self.frame.panel][i],
            focused: self.widgets[i]
                .focused()
                .filter(|_| self.zone == Zone::Column(i)),
            hover: self.hover.filter(|h| h.0 == i).map(|h| h.1),
            card: i == 2,
        };
        let scene = Scene {
            view: &self.view,
            frame: &self.frame,
            parts: [part(0), part(1), part(2)],
            top: match self.zone {
                Zone::Top(i) => Some(i),
                _ => None,
            },
            wheel_focused: self.zone == Zone::Wheel,
            rings: self.rings,
            caret: self.caret,
            icon: icon.as_deref(),
            wheel: wheel.as_ref(),
            preview: self
                .editing
                .preview
                .as_ref()
                .map(|(_, _, _, picture)| picture),
            ghost: self
                .editing
                .ghost
                .as_ref()
                .map(|(text, at)| (text.as_str(), *at)),
        };
        let mut painter = Painter {
            pix,
            text: Type {
                renderer: &mut self.renderer,
                scale: self.scale,
            },
            pal,
        };
        painter.scene(&scene);
        let mut pixels = painter.pix.take();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        // Only the rows that are not as they were are sent.
        let row = w as usize * 4;
        let (first, last) = if pixels.len() == self.pixels.len() {
            let differs = |(a, b): (&[u8], &[u8])| a != b;
            let mut rows = pixels.chunks_exact(row).zip(self.pixels.chunks_exact(row));
            let first = rows.position(differs);
            let mut rows = pixels.chunks_exact(row).zip(self.pixels.chunks_exact(row));
            match (first, rows.rposition(differs)) {
                (Some(first), Some(last)) => (first, last + 1),
                _ => (0, 0),
            }
        } else {
            (0, h as usize)
        };
        self.pixels = pixels;
        self.put(first as i32, (last - first) as i32);
        if self.renderer.held_bytes() > 4 << 20 {
            self.renderer.trim();
        }
    }

    /// Sends `rows` rows of the picture from row `from` to the window.
    pub(super) fn put(&self, from: i32, rows: i32) {
        let width = self.size.0;
        let row = usize::try_from(width).unwrap_or(0) * 4;
        if row == 0 || rows <= 0 || self.pixels.len() < row * (from + rows) as usize {
            return;
        }
        // As many rows as one request takes.
        let most = (self.conn.maximum_request_bytes() - 64) / row;
        let start = from as usize * row;
        let part = &self.pixels[start..start + rows as usize * row];
        for (i, chunk) in part.chunks(most.max(1) * row).enumerate() {
            let y = from + (i * most.max(1)) as i32;
            let _ = self.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                width as u16,
                (chunk.len() / row) as u16,
                0,
                y as i16,
                0,
                self.depth,
                chunk,
            );
        }
    }

    /// For the run that drives the window: where each control is.
    #[cfg(feature = "e2e")]
    pub(super) fn report(&mut self) {
        let mut all = Vec::new();
        let mut put = |name: &str, r: Rect| {
            all.push(format!("{name}@{},{}", r.x + r.w / 2, r.y + r.h / 2));
        };
        for (i, name) in ["Undo", "Reload", "Keep editing", "Close without saving"]
            .into_iter()
            .enumerate()
        {
            if self.top(i) {
                put(name, self.top_rect(i));
            }
        }
        self.report_wheel(&mut put);
        for i in 0..3 {
            let area = self.area(i);
            for place in self.columns[i]
                .places
                .iter()
                .filter(|p| p.shown && !p.beside)
            {
                let items = self.items(i);
                let label = || {
                    let before = items[..place.item].iter().rev();
                    before
                        .filter_map(|item| match item {
                            Item::Label(text) => Some(text.to_string()),
                            _ => None,
                        })
                        .next()
                        .unwrap_or_default()
                };
                let name = match &items[place.item] {
                    Item::Button { text, .. } => text.clone(),
                    Item::Check { text, .. } => text.to_string(),
                    Item::Edit { .. } | Item::Choice { .. } => label(),
                    Item::Grid { .. } => "grid".to_owned(),
                    Item::Steps { .. } => "steps".to_owned(),
                    _ => continue,
                };
                let mut r = place.rect;
                if matches!(items[place.item], Item::Choice { .. }) {
                    r.h = (32.0 * self.scale) as i32;
                }
                r.x += area.x;
                r.y += area.y - self.widgets[i].scroll();
                put(&name, r);
            }
        }
        let line = format!("title={} at=[{}]", self.view.title, all.join(";"));
        if line != self.reported {
            tracing::info!("settings ui {line}");
            self.reported = line;
        }
    }
}
