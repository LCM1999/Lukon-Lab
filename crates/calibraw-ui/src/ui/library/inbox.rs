//! A shooting session is local to the currently displayed folder. The catalog
//! remains authoritative; camera sessions publish new photos only.
use super::*;
use crate::pipeline::{is_camera_raw_path, RenderedImageFormat};
use moduwu_design::{labelled_icon_button, ButtonKind};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Format {
    #[default]
    All,
    Jpeg,
    Raw,
}

impl Format {
    fn of(asset: &LibraryAsset) -> Self {
        let name = Path::new(&asset.display_name);
        if RenderedImageFormat::from_path(name) == Some(RenderedImageFormat::Jpeg) {
            Self::Jpeg
        } else if is_camera_raw_path(name) {
            Self::Raw
        } else {
            Self::All
        }
    }
}

#[derive(Default)]
pub(super) struct Inbox {
    seen: HashSet<LibraryAssetId>,
    format: Format,
    only_new: bool,
    arrivals: usize,
    watch: Option<watch::FolderWatch>,
    camera: camera::CameraPanel,
}

impl Inbox {
    pub(super) fn includes(&self, asset: &LibraryAsset) -> bool {
        (!self.only_new || !self.seen.contains(&asset.id))
            && (self.format == Format::All || self.format == Format::of(asset))
    }

    fn acknowledge(&mut self, entries: &[LibraryEntry]) {
        self.seen = entries.iter().map(|entry| entry.asset.id.clone()).collect();
        self.arrivals = 0;
        self.only_new = false;
    }

    pub(super) fn reset_filters(&mut self) {
        self.only_new = false;
        self.format = Format::All;
    }
}

impl LibraryState {
    pub(crate) fn toggle_inbox(&mut self) {
        if self.inbox.take().is_some() {
            self.retain_visible_selection(&self.visible_entry_indices());
        } else if self.location.is_some() && self.catalog_ready && !self.scanning {
            let mut inbox = Inbox::default();
            inbox.acknowledge(&self.entries);
            inbox.watch = watch::FolderWatch::for_library(self);
            inbox.camera = camera::CameraPanel::for_library(self);
            self.inbox = Some(inbox);
        }
    }

    pub(crate) fn poll_camera(&mut self, ctx: &egui::Context) {
        if let Some(inbox) = &mut self.inbox {
            inbox.camera.poll(ctx);
        }
    }

    pub(crate) fn resume_inbox_after_link(&mut self, key: &str) {
        self.media.resume_inbox = self.inbox.as_ref().map(|_| key.to_owned());
    }

    pub(super) fn inbox_catalog_ready(&mut self) {
        if self.media.resume_inbox.take().as_ref() == Some(&self.media.root) && self.inbox.is_none()
        {
            self.toggle_inbox();
        }
        if let Some(inbox) = &mut self.inbox {
            inbox.arrivals = self
                .entries
                .iter()
                .filter(|entry| !inbox.seen.contains(&entry.asset.id))
                .count();
        }
    }

    // Resolve the complete set before changing any selection. Missing or
    // ambiguous partners and two JPEGs naming one RAW block the switch.
    fn selected_originals(&self) -> HashSet<LibraryAssetId> {
        self.entries
            .iter()
            .filter(|entry| self.is_selected(&entry.asset.id))
            .filter_map(|entry| self.raw_companions.original(&entry.asset.id).cloned())
            .collect()
    }

    fn select_originals(&mut self, originals: HashSet<LibraryAssetId>) {
        if originals.is_empty() || originals.len() != self.selected_count() {
            return;
        }
        let Some(inbox) = &mut self.inbox else { return };
        inbox.format = Format::Raw;
        inbox.only_new = false;
        self.clear_search();
        self.photo_filter = LibraryPhotoFilter::default();
        self.clear_selection();
        let mut ordered: Vec<_> = originals.into_iter().collect();
        ordered.sort_unstable_by_key(|id| self.entry_indices.get(id).copied());
        for original in &ordered {
            self.add_to_selection(original);
        }
        if let Some(first) = ordered.into_iter().next() {
            self.activate_id(first);
        }
    }

    fn single_raw(&self) -> Option<LibraryAsset> {
        if self.selected_count() != 1 {
            return None;
        }
        let selected = &self
            .entries
            .iter()
            .find(|entry| self.is_selected(&entry.asset.id))?
            .asset;
        let id = match Format::of(selected) {
            Format::Jpeg => self.raw_companions.original(&selected.id)?,
            Format::Raw => &selected.id,
            Format::All => return None,
        };
        Some(
            self.entries
                .get(*self.entry_indices.get(id)?)?
                .asset
                .clone(),
        )
    }

    pub(super) fn show_inbox(&mut self, ui: &mut Ui) -> Option<LibraryAsset> {
        self.inbox.as_ref()?;
        // The header can change search or review filters during this frame.
        if self.selected_count() != 0 {
            self.retain_visible_selection(&self.visible_entry_indices());
        }
        let ready = !self.scanning && !self.local_mutation_in_progress() && self.catalog_ready;
        let selected = self.selected_count();
        let originals = (selected > 0
            && self.entries.iter().any(|entry| {
                self.is_selected(&entry.asset.id) && Format::of(&entry.asset) == Format::Jpeg
            }))
        .then(|| self.selected_originals());
        let raw = self.single_raw();
        let mut develop = false;
        let inbox = self.inbox.as_mut()?;
        let mut refresh = false;
        let mut switch = false;
        if ready {
            if let Some(watch) = &mut inbox.watch {
                refresh = watch.changed(ui.ctx(), &self.entries);
            }
        }
        let compact = ui.available_width() < 440.0;
        refresh |= inbox.camera.show(ui, ready);
        if std::mem::take(&mut inbox.camera.link_requested) {
            self.media.link_dialog = Some(LinkTarget::Folder);
        }
        if !self.media.root.is_empty() && self.view.include_subfolders {
            ui.weak(tr("Turn off Include subfolders to watch this folder"));
        }
        ui.horizontal_wrapped(|ui| {
            let kind = |selected| {
                if selected {
                    ButtonKind::Selected
                } else {
                    ButtonKind::Ghost
                }
            };
            for (format, label) in [
                (Format::All, tr("All")),
                (Format::Jpeg, "JPEG"),
                (Format::Raw, "RAW"),
            ] {
                if labelled_icon_button(ui, kind(inbox.format == format), None, label, None)
                    .clicked()
                {
                    inbox.format = format;
                }
            }
            let new = tr_fmt("New · {count}", &[("count", &inbox.arrivals)]);
            if labelled_icon_button(ui, kind(inbox.only_new), None, &new, None).clicked() {
                inbox.only_new = !inbox.only_new;
            }
            if inbox.arrivals != 0
                && ui
                    .add_enabled(ready, |ui: &mut Ui| {
                        labelled_icon_button(ui, ButtonKind::Ghost, None, tr("Mark all seen"), None)
                    })
                    .clicked()
            {
                inbox.acknowledge(&self.entries);
            }
            if let Some(photo) = &raw {
                develop = ui
                    .add_enabled(ready, |ui: &mut Ui| {
                        labelled_icon_button(
                            ui,
                            ButtonKind::Secondary,
                            None,
                            tr("Develop RAW"),
                            None,
                        )
                    })
                    .on_hover_text(&photo.display_name)
                    .clicked();
            }
            if let Some(ids) = &originals {
                let label = tr_fmt(
                    "Select RAW · {matched}/{total}",
                    &[("matched", &ids.len()), ("total", &selected)],
                );
                switch = ui
                    .add_enabled(ready && ids.len() == selected, |ui: &mut Ui| {
                        labelled_icon_button(ui, ButtonKind::Secondary, None, &label, None)
                    })
                    .on_hover_text(tr("Select matching originals and clear filters"))
                    .on_disabled_hover_text(tr("Select JPEGs with a unique RAW in this folder"))
                    .clicked();
            }
            let watching = inbox
                .watch
                .as_ref()
                .is_some_and(watch::FolderWatch::running);
            let label = if self.scanning {
                tr("Scanning…")
            } else if watching {
                tr("Watching folder")
            } else {
                tr("Check arrivals")
            };
            refresh |= ui
                .add_enabled(ready, |ui: &mut Ui| {
                    if compact && !watching && !self.scanning {
                        moduwu_design::ghost_icon_button(
                            ui,
                            egui_phosphor::bold::ARROW_CLOCKWISE,
                            egui::Vec2::splat(44.0),
                            label,
                        )
                    } else {
                        labelled_icon_button(ui, ButtonKind::Ghost, None, label, None)
                    }
                })
                .clicked();
        });
        if let Some(ids) = originals.filter(|_| switch) {
            self.select_originals(ids);
        }
        if refresh {
            self.rescan(ui.ctx());
        }
        moduwu_design::section_divider(ui);
        if develop {
            self.clear_selection();
            return raw;
        }
        None
    }
}
