use super::*;

impl Session {
    /// The lines of the Add-ons page, when it is showing: a download moved.
    pub fn progress_items(&self) -> Option<Vec<Item>> {
        self.model
            .as_ref()
            .filter(|m| m.page == Page::Addons)
            .map(form::items)
    }

    pub fn view(&mut self) -> View {
        if let Some(model) = &mut self.model {
            model.settle();
        }
        let model = self.model.as_ref();
        let wheels = model.is_some_and(|m| m.page == Page::Wheels);
        let errors = model.map_or(&[][..], |m| &m.errors);
        let typed = model.is_some_and(Model::has_typed);
        let status = if !errors.is_empty() || typed {
            "Not saved"
        } else if self.saved {
            "Saved"
        } else {
            ""
        };
        let question = self.asking.then_some("Close without saving?");
        let banner = question
            .into_iter()
            .chain((self.asking && typed).then_some(form::BAD_ADDRESS))
            .chain(self.problem.iter().chain(errors).map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        let panel = match model {
            Some(model) => form::items(model),
            None => vec![
                Item::Error("Settings could not be loaded.".to_owned()),
                Item::Hint(self.load_error.clone()),
                form::button(Cmd::Retry, "Retry"),
            ],
        };
        let (rows, row) = model.map(Model::rows).unwrap_or_default();

        // "Saved", "Not saved", errors and what the last drag did, once each time they change.
        let mut lines = vec![status.to_owned(), banner.clone()];
        lines.extend(panel.iter().filter_map(|item| match item {
            Item::Error(text) => Some(text.clone()),
            _ => None,
        }));
        if let Some(model) = model {
            lines.extend(model.message.clone());
            if model.page == Page::Wheels {
                lines.extend(rows.get(row).cloned());
            }
            if model.page == Page::Addons {
                lines.push(model.addons.said.clone());
            }
        }
        lines.retain(|line| !line.is_empty());
        let said = lines.join(". ");
        let announce = (said != self.said && !said.is_empty()).then(|| said.clone());

        let mut tray = match model {
            Some(model) if wheels => form::tray(model.more),
            _ => Vec::new(),
        };
        // "Add" is off while the level it would add to is full.
        for item in &mut tray {
            if let Item::Button {
                cmd: Cmd::AddItem,
                enabled,
                ..
            } = item
            {
                *enabled = model.is_some_and(|m| m.level_full().is_none());
            }
        }

        let view = View {
            title: model.map_or_else(String::new, title),
            status,
            banner,
            reload: !self.asking && errors.iter().any(|e| e == CHANGED),
            asking: self.asking,
            undo: model
                .filter(|m| m.page != Page::Addons)
                .map(|m| m.editor.can_undo()),
            wheels,
            nav: model.map(form::nav).unwrap_or_default(),
            tray,
            panel,
            rows,
            row,
            hint: model.map_or_else(String::new, |m| {
                let full = m.full_line().map(|full| full.text());
                let empty = m.level_end() == Spot::Slot(0);
                m.message
                    .as_deref()
                    .or(full)
                    .or(empty.then_some(form::EMPTY_LINE))
                    .unwrap_or(form::HINT_LINE)
                    .to_owned()
            }),
            announce,
        };
        self.said = said;
        view
    }
}

/// What the row under the title bar names: the current wheel or page.
fn title(model: &Model) -> String {
    match model.page {
        Page::General => "General".to_owned(),
        Page::Converter => "Converter".to_owned(),
        Page::Addons => "Add-ons".to_owned(),
        Page::Wheels if model.new_wheel.is_some() => "New wheel".to_owned(),
        Page::Wheels => editor::wheel_display_name(model.config(), &model.wheel),
    }
}
