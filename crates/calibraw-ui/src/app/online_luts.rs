//! A fixed, opt-in catalog. Only the selected public asset is requested.
//! https://www.lightframes.si/free-presets-luts (CC0-1.0, 33^3, sRGB).
use super::{spawn_ui_worker, CalibRawApp, ErrorKind};
use crate::i18n::{tr, tr_fmt};
use crate::luts::LutId;
use std::io::Read;
use std::sync::mpsc;
use std::time::Duration;

pub(crate) struct CatalogLook {
    pub(crate) title: &'static str,
    pub(crate) fingerprint: u64,
    slug: &'static str,
    offline: &'static [u8],
}

macro_rules! look {
    ($name:literal, $slug:literal, $id:literal) => {
        CatalogLook {
            title: $name,
            fingerprint: $id,
            slug: $slug,
            offline: include_bytes!(concat!("../../assets/lightframes/", $slug, ".cube.gz")),
        }
    };
}

pub(crate) const ONLINE_LOOKS: &[CatalogLook] = &[
    look!("Coastal Mist", "coastal-mist", 0x3e39798cbd3939a5),
    look!("Ember Portrait", "ember-portrait", 0x1503390903a3226b),
    look!("Golden Hour Glow", "golden-hour-glow", 0xf22c5509be23be74),
    look!("Ink Stone", "ink-stone", 0xa74e4e9b24bc8662),
    look!("Midnight City", "midnight-city", 0x258c174ec12e3f3e),
    look!("Rose Fade", "rose-fade", 0xb04ce9ab97832ae9),
    look!("Sage Garden", "sage-garden", 0xec776169b1b57f10),
    look!("Silver Rain", "silver-rain", 0xc9a00db03591f784),
];

const LIMIT: u64 = 1_050_000;

impl CatalogLook {
    fn fetch(&self) -> Result<Vec<u8>, ureq::Error> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(6)))
            .build()
            .into();
        let url = format!(
            "https://www.lightframes.si/downloads/free-presets-pack/{0}/{0}.cube",
            self.slug
        );
        agent
            .get(&url)
            .call()?
            .body_mut()
            .with_config()
            .limit(LIMIT)
            .read_to_vec()
    }

    fn load(&self) -> Result<(Vec<u8>, bool), String> {
        // Match the existing library identity to avoid changing the look
        // when the upstream collection is updated. The library parses it again.
        if let Ok(bytes) = self.fetch() {
            if LutId::of_bytes(&bytes).fingerprint() == self.fingerprint {
                return Ok((bytes, false));
            }
        }
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(self.offline)
            .take(LIMIT)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if LutId::of_bytes(&bytes).fingerprint() != self.fingerprint {
            return Err(tr("Invalid LUT").to_owned());
        }
        Ok((bytes, true))
    }
}

pub(super) struct Download {
    item: &'static CatalogLook,
    receiver: mpsc::Receiver<Result<(Vec<u8>, bool), String>>,
}

impl CalibRawApp {
    pub(crate) fn download_lut(&mut self, index: usize) {
        let Some(item) = ONLINE_LOOKS.get(index) else {
            return;
        };
        if self.luts.download.is_some() {
            return;
        }
        self.luts.download = Some(Download {
            item,
            receiver: spawn_ui_worker(&self.egui_ctx, move || item.load()),
        });
    }

    pub(super) fn poll_online_lut(&mut self) {
        let Some(job) = self.luts.download.as_ref() else {
            return;
        };
        let item = job.item;
        let result = match job.receiver.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(tr("Download failed").to_owned()),
        };
        self.luts.download = None;
        // Never apply a delayed download to a different photo or overwrite
        // the user's edits. The new row is ready to select in the library.
        match result.and_then(|(bytes, offline)| {
            self.luts
                .import_bytes(&bytes, &format!("{}.cube", item.title))
                .map(|()| offline)
        }) {
            Ok(offline) => {
                let text = if offline {
                    "Added {name} from the offline collection"
                } else {
                    "Downloaded {name}"
                };
                self.ui.notice = Some(tr_fmt(text, &[("name", &item.title)]));
            }
            Err(error) => self.report_error(ErrorKind::Luts, error),
        }
    }
}
