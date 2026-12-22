//! Poll only the open folder. File IO stays off the UI thread. Two identical
//! snapshots debounce a burst; the sender should still publish by atomic rename.
use super::*;
use std::time::UNIX_EPOCH;

type Snapshot = HashMap<LibraryAssetId, (u64, u64)>;
const INTERVAL: Duration = Duration::from_secs(3);

#[derive(Clone)]
enum Source {
    Local(PathBuf),
    Linked(Arc<dyn Platform>),
}

impl Source {
    fn snapshot(&self) -> io::Result<Snapshot> {
        match self {
            Self::Local(path) => snapshot(path),
            Self::Linked(platform) => {
                // Only the already granted folder, through the same document
                // provider as the library scan. No camera or network permission.
                let docs = platform
                    .list_library_documents(false)
                    .map_err(io::Error::other)?;
                if docs.len() > MAX_LIBRARY_FILES {
                    return Err(io::Error::other("Folder exceeds library capacity"));
                }
                Ok(docs
                    .into_iter()
                    .map(|doc| {
                        (
                            LibraryAssetId::Android(doc.uri),
                            (doc.bytes, doc.modified_seconds),
                        )
                    })
                    .collect())
            }
        }
    }
}

pub(super) struct FolderWatch {
    source: Source,
    next: Instant,
    pending: Option<mpsc::Receiver<io::Result<Snapshot>>>,
    candidate: Option<Snapshot>,
    paused: bool,
}

impl FolderWatch {
    pub(super) fn for_library(library: &LibraryState) -> Option<Self> {
        if library.view.include_subfolders {
            return None;
        }
        let source = if library.platform.caps().has_folders() {
            Source::Local(library.folder.clone()?)
        } else if library.platform.caps().linked_folders && !library.media.root.is_empty() {
            Source::Linked(Arc::clone(&library.platform))
        } else {
            return None;
        };
        Some(Self {
            source,
            next: Instant::now() + INTERVAL,
            pending: None,
            candidate: None,
            paused: false,
        })
    }

    pub(super) fn running(&self) -> bool {
        !self.paused
    }

    pub(super) fn changed(&mut self, ctx: &egui::Context, entries: &[LibraryEntry]) -> bool {
        if self.paused {
            return false;
        }
        if let Some(rx) = &self.pending {
            let result = rx.try_recv();
            if matches!(result, Err(mpsc::TryRecvError::Empty)) {
                ctx.request_repaint_after(INTERVAL);
                return false;
            }
            self.pending = None;
            let Ok(Ok(snapshot)) = result else {
                self.paused = true;
                self.candidate = None;
                return false;
            };
            self.next = Instant::now() + INTERVAL;
            ctx.request_repaint_after(INTERVAL);
            if snapshot.len() == entries.len()
                && entries.iter().all(|entry| {
                    let meta = &entry.asset.metadata;
                    snapshot.get(&entry.asset.id) == Some(&(meta.bytes, meta.modified_seconds))
                })
            {
                self.candidate = None;
            } else if self.candidate.as_ref() == Some(&snapshot) {
                self.candidate = None;
                return true;
            } else {
                self.candidate = Some(snapshot);
            }
            return false;
        }
        let wait = self.next.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return false;
        }
        let source = self.source.clone();
        let repaint = ctx.clone();
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("lukon-inbox".into())
            .spawn(move || {
                if tx.send(source.snapshot()).is_ok() {
                    repaint.request_repaint();
                }
            });
        if spawned.is_ok() {
            self.pending = Some(rx);
            ctx.request_repaint_after(INTERVAL);
        } else {
            self.paused = true;
        }
        false
    }
}

fn snapshot(folder: &Path) -> io::Result<Snapshot> {
    let mut photos = Snapshot::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() || !is_supported_image_path(&entry.path()) {
            continue;
        }
        if photos.len() >= MAX_LIBRARY_FILES {
            return Err(io::Error::other("Folder exceeds library capacity"));
        }
        let metadata = entry.metadata()?;
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |duration| duration.as_secs());
        photos.insert(
            LibraryAssetId::Desktop(entry.path()),
            (metadata.len(), modified),
        );
    }
    Ok(photos)
}
