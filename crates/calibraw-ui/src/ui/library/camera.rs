//! Explicitly started camera transfers, scoped to one inbox and its fixed destination.
use super::*;
use lukon_camera::Receiver;
use moduwu_design::{labelled_icon_button, ButtonKind};

#[derive(Default)]
pub(super) struct CameraPanel {
    folder: Option<PathBuf>,
    usb: Option<Arc<dyn Platform>>,
    address: String,
    expanded: bool,
    receiver: Option<Receiver>,
    usb_active: bool,
    message: String,
    count: usize,
    scanned: usize,
    next_status: Option<Instant>,
    reveal: bool,
    hotspot: Option<String>,
    lost: Option<Instant>,
    next_network: Option<Instant>,
    pub(super) link_requested: bool,
}

impl Drop for CameraPanel {
    fn drop(&mut self) {
        self.stop();
    }
}

impl CameraPanel {
    pub(super) fn for_library(library: &LibraryState) -> Self {
        let mut panel = Self::default();
        let caps = library.platform.caps();
        if caps.has_folders() {
            panel.folder = library.folder.clone();
        } else if caps.linked_folders && library.media.root.is_empty() {
            // The native USB service resolves its own destination; only the
            // Rust FTP receiver requires an absolute filesystem path.
            panel.usb = Some(Arc::clone(&library.platform));
            panel.expanded = true;
            let root = Path::new(&library.media.root_location);
            let relative = Path::new(&library.media.folder);
            if root.is_absolute()
                && relative
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                panel.folder = Some(root.join(relative));
            }
        }
        panel
    }

    fn stop(&mut self) {
        self.receiver = None;
        self.hotspot = None;
        self.lost = None;
        self.next_network = None;
        if self.usb_active {
            if let Some(platform) = &self.usb {
                let _ = platform.camera_usb(2);
            }
        }
        self.usb_active = false;
        self.reveal = false;
        self.next_status = None;
    }

    fn usb_command(&mut self, action: i32) {
        let Some(platform) = &self.usb else { return };
        match platform.camera_usb(action) {
            Err(error) => {
                self.stop();
                self.message = error;
            }
            Ok(status) => {
                let (count, state) = status.split_once('|').unwrap_or(("0", "error"));
                self.count = count.parse().unwrap_or_default();
                self.usb_active = matches!(
                    state,
                    "opening"
                        | "permission"
                        | "baseline"
                        | "ready"
                        | "copying"
                        | "retry"
                        | "conflict"
                );
                self.message = match state {
                    "permission" => tr("Allow USB access on the phone"),
                    "baseline" | "opening" => tr("Indexing card…"),
                    "ready" => tr("USB ready · shoot now"),
                    "copying" => tr("Receiving photo…"),
                    "retry" => tr("USB read pending · retrying"),
                    "conflict" => tr("USB active · file conflict or size limit"),
                    "absent" => tr("Connect a USB MTP/PTP camera"),
                    "multiple" => tr("Connect only one camera"),
                    "denied" => tr("USB permission unavailable"),
                    "busy" => tr("USB is closing · try again"),
                    "folder" => tr("Choose an app library folder"),
                    _ => tr("Check USB, memory card and MTP/PTP mode"),
                }
                .to_owned();
            }
        }
    }

    fn start_wifi(&mut self, direct: bool) -> io::Result<()> {
        let folder = self
            .folder
            .as_deref()
            .ok_or_else(|| io::Error::other(tr("Choose an app library folder")))?;
        let receiver = if direct {
            let link = self
                .usb
                .as_ref()
                .ok_or_else(|| io::Error::other("Wi-Fi"))?
                .camera_network()
                .map_err(io::Error::other)?;
            let (ip, peer) = link
                .split_once('|')
                .filter(|(_, peer)| !peer.is_empty() && *peer != "online")
                .ok_or_else(|| io::Error::other(tr("Join the camera FTP hotspot first")))?;
            let receiver = Receiver::camera_hotspot(
                ip.parse().map_err(io::Error::other)?,
                peer.parse().map_err(io::Error::other)?,
                folder,
            )?;
            self.hotspot = Some(link);
            receiver
        } else {
            Receiver::start(
                self.address.trim().parse().map_err(io::Error::other)?,
                2121,
                folder,
            )?
        };
        self.receiver = Some(receiver);
        self.count = 0;
        self.scanned = 0;
        self.reveal = false;
        self.message = tr("Listening").to_owned();
        Ok(())
    }

    // Z50II can restart its AP between profile validation and login. Keep the
    // IP-bound listener briefly across a missing route but never follow a new one.
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        if !self.usb_active && self.receiver.is_none() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        if self.next_status.is_some_and(|time| time > Instant::now()) {
            return;
        }
        self.next_status = Some(Instant::now() + Duration::from_millis(500));
        if let (Some(expected), Some(platform)) = (&self.hotspot, &self.usb) {
            if self.next_network.is_none_or(|t| t <= Instant::now()) {
                self.next_network = Some(Instant::now() + Duration::from_secs(2));
                let route = platform.camera_network().unwrap_or_default();
                if route == *expected {
                    if let Some(receiver) = &self.receiver {
                        receiver.confirm_hotspot();
                    }
                    self.lost = None;
                } else if route.is_empty()
                    || route.ends_with('|')
                        && route.split_once('|').map(|x| x.0)
                            == expected.split_once('|').map(|x| x.0)
                {
                    self.lost.get_or_insert_with(Instant::now);
                } else {
                    self.stop();
                    self.message = tr("Network changed · stopped").to_owned();
                    return;
                }
            }
            if self
                .lost
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(90))
            {
                self.stop();
                self.message = tr("Network changed · stopped").to_owned();
                return;
            }
        }
        if self.usb_active {
            self.usb_command(0);
        }
        if let Some(receiver) = &self.receiver {
            let status = receiver.status();
            self.count = status.received;
            let state = if status.stopped {
                tr("Stopped")
            } else if self.lost.is_some() {
                tr("Waiting for camera Wi-Fi")
            } else if status.connected {
                tr("Camera connected")
            } else {
                tr("Listening")
            };
            self.message = format!(
                "{} · {} {} · {} {}   {}",
                state,
                tr("Duplicates"),
                status.repeats,
                tr("Rejected files"),
                status.rejected,
                status.last
            );
            if status.stopped {
                self.receiver = None;
                self.hotspot = None;
                self.lost = None;
            }
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, ready: bool) -> bool {
        if self.folder.is_none() && self.usb.is_none() {
            return false;
        }
        self.poll(ui.ctx());
        let active = self.usb_active || self.receiver.is_some();
        ui.horizontal_wrapped(|ui| {
            if !active {
                let kind = if self.expanded {
                    ButtonKind::Selected
                } else {
                    ButtonKind::Secondary
                };
                if labelled_icon_button(ui, kind, None, tr("Connect camera"), None).clicked() {
                    self.expanded = !self.expanded;
                }
                if self.expanded
                    && self.usb.is_some()
                    && ui
                        .add_enabled(ready, |ui: &mut Ui| {
                            labelled_icon_button(
                                ui,
                                ButtonKind::Primary,
                                None,
                                tr("Camera hotspot"),
                                None,
                            )
                        })
                        .clicked()
                {
                    if let Err(e) = self.start_wifi(true) {
                        self.message = e.to_string();
                    }
                }
                if self.expanded
                    && self.usb.is_some()
                    && ui
                        .add_enabled(ready, |ui: &mut Ui| {
                            labelled_icon_button(ui, ButtonKind::Secondary, None, "USB · MTP", None)
                        })
                        .clicked()
                {
                    self.count = 0;
                    self.scanned = 0;
                    self.usb_command(1);
                }
                if self.expanded
                    && self.usb.is_some()
                    && ui
                        .add_enabled(ready, |ui: &mut Ui| {
                            labelled_icon_button(
                                ui,
                                ButtonKind::Secondary,
                                None,
                                tr("Link a folder"),
                                None,
                            )
                        })
                        .clicked()
                {
                    self.link_requested = true;
                }
            } else {
                ui.strong(format!(
                    "{} · {} {}",
                    if self.usb_active { "USB" } else { "Wi-Fi" },
                    tr("Received"),
                    self.count
                ));
                if labelled_icon_button(ui, ButtonKind::Secondary, None, tr("Disconnect"), None)
                    .clicked()
                {
                    self.stop();
                    self.message = tr("Stopped").to_owned();
                }
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
        if let (Some(_), Some(receiver)) = (&self.hotspot, &self.receiver) {
            ui.horizontal_wrapped(|ui| {
                ui.strong(receiver.address().ip().to_string());
                ui.weak(tr("FTP 2121 · anonymous · home folder · PASV"));
            });
        } else if let Some(receiver) = &self.receiver {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("FTP {}   lukon", receiver.address()));
                if labelled_icon_button(
                    ui,
                    ButtonKind::Ghost,
                    None,
                    if self.reveal {
                        tr("Hide password")
                    } else {
                        tr("Show password")
                    },
                    None,
                )
                .clicked()
                {
                    self.reveal = !self.reveal;
                }
                if self.reveal {
                    ui.monospace(receiver.password());
                }
            });
        } else if self.expanded && !self.usb_active {
            if self.usb.is_some() {
                ui.weak(tr("Nikon FTP · trusted hotspot only · LUMIX Lab folder"));
            } else {
                ui.weak(tr("Experimental FTP · unencrypted · trusted Wi-Fi only"));
            }
            ui.horizontal_wrapped(|ui| {
                if self.usb.is_some()
                    && labelled_icon_button(ui, ButtonKind::Ghost, None, tr("FTP account"), None)
                        .clicked()
                {
                    self.reveal = !self.reveal;
                    if self.reveal && self.address.is_empty() {
                        if let Some(link) = self.usb.as_ref().and_then(|p| p.camera_network().ok())
                        {
                            if let Some((ip, _)) = link.split_once('|') {
                                self.address = ip.to_owned();
                            }
                        }
                    }
                }
                if self.usb.is_some() && !self.reveal {
                    return;
                }
                ui.add_sized(
                    [158.0, moduwu_design::Metrics::of(ui.ctx()).control_height],
                    moduwu_design::singleline_text_edit(&mut self.address)
                        .hint_text(tr("This device’s IPv4"))
                        .char_limit(15),
                );
                if ui
                    .add_enabled(ready, |ui: &mut Ui| {
                        labelled_icon_button(
                            ui,
                            ButtonKind::Secondary,
                            None,
                            tr("Start Wi-Fi"),
                            None,
                        )
                    })
                    .clicked()
                {
                    if let Err(e) = self.start_wifi(false) {
                        self.message = format!("FTP · {e}");
                    }
                }
            });
        }
        if self.usb_active || self.receiver.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        if ready && self.scanned != self.count {
            self.scanned = self.count;
            return true;
        }
        false
    }
}
