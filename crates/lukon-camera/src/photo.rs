use super::{read_some, Session};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

const LIMIT: u64 = 256 * 1024 * 1024;
const QUOTA: u64 = 8 * 1024 * 1024 * 1024;

pub(super) fn filename(input: &str) -> Option<&str> {
    let name = input
        .strip_prefix('/')
        .or_else(|| input.strip_prefix("./"))
        .unwrap_or(input);
    let (stem, ext) = name.rsplit_once('.')?;
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM0", "LPT0", "CLOCK$"];
    let upper = stem.to_ascii_uppercase();
    if stem.is_empty()
        || name.len() > 128
        || !stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || reserved.contains(&upper.as_str())
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit())
        || !matches!(
            ext.to_ascii_lowercase().as_str(),
            "nef" | "jpg" | "jpeg" | "rw2"
        )
    {
        return None;
    }
    Some(name)
}

fn same_bytes(a: &mut File, b: &mut File) -> io::Result<bool> {
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    a.rewind()?;
    let mut x = vec![0; 65536];
    let mut y = vec![0; 65536];
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

// Z50II stores the sensor payload in a strip in a SubIFD. A clean TCP EOF
// does not establish completeness. Inspect the declared extents without
// decoding any pixel data. TIFF 6.0 StripOffsets/StripByteCounts, TIFF
// Technical Note 1 SubIFDs; Panasonic 0x118 per rawler 0.8 decoders/rw2.rs.
// Deliberately bound the number of directories, records and seeks.
fn raw_extents(f: &mut File, head: [u8; 8], nikon: bool) -> io::Result<bool> {
    let big = head[0] == b'M';
    let word = |b: [u8; 2]| {
        if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        }
    };
    let number = |b: [u8; 4]| {
        if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        }
    };
    let len = f.metadata()?.len();
    let mut offsets = vec![number([head[4], head[5], head[6], head[7]])];
    let mut sensor = false;
    let mut root = true;
    while let Some(offset) = offsets.pop() {
        f.seek(SeekFrom::Start(offset.into()))?;
        let mut count = [0; 2];
        f.read_exact(&mut count)?;
        let n = usize::from(word(count));
        if n > 1024 {
            return Ok(false);
        }
        let mut records = vec![0; n * 12];
        f.read_exact(&mut records)?;
        let mut start = 0;
        let mut size = 0;
        let mut cfa = false;
        for tag in records.chunks_exact(12) {
            let id = word([tag[0], tag[1]]);
            let kind = word([tag[2], tag[3]]);
            let items = number([tag[4], tag[5], tag[6], tag[7]]);
            let value = number([tag[8], tag[9], tag[10], tag[11]]);
            match (id, kind, items) {
                (330, 4 | 13, 1..=32) if nikon && root && offsets.is_empty() => {
                    if items == 1 {
                        offsets.push(value);
                    } else {
                        f.seek(SeekFrom::Start(value.into()))?;
                        for _ in 0..items {
                            let mut bytes = [0; 4];
                            f.read_exact(&mut bytes)?;
                            offsets.push(number(bytes));
                        }
                    }
                }
                (262, 3, 1) => cfa = word([tag[8], tag[9]]) == 32803,
                (273, 4, 1) => start = u64::from(value),
                (279, 4, 1) => size = u64::from(value),
                (280, 4, 1) if !nikon && value > 0 => sensor = u64::from(value) < len,
                _ => {}
            }
        }
        if start > 0 && size > 0 {
            if start + size > len {
                return Ok(false);
            }
            sensor |= cfa;
        }
        root = false;
    }
    Ok(sensor)
}

// Transport sanity checks only, not a substitute for decoding the file.
fn check(f: &mut File, name: &str) -> io::Result<()> {
    f.rewind()?;
    let mut head = [0; 8];
    f.read_exact(&mut head)?;
    let name = name.to_ascii_lowercase();
    let valid = if name.ends_with(".nef") {
        matches!(&head[..4], b"II*\0" | b"MM\0*") && raw_extents(f, head, true)?
    } else if name.ends_with(".rw2") {
        &head[..4] == b"IIU\0" && raw_extents(f, head, false)?
    } else {
        f.seek(SeekFrom::End(-2))?;
        let mut tail = [0; 2];
        f.read_exact(&mut tail)?;
        head[..3] == [255, 216, 255] && tail == [255, 217]
    };
    if !valid {
        return Err(io::Error::other("Unexpected photo signature"));
    }
    Ok(())
}

pub(super) fn store(
    session: &Session,
    dir: &Path,
    name: &str,
    mut data: TcpStream,
    quota: &mut u64,
    advertised: Option<u64>,
) -> io::Result<bool> {
    data.set_read_timeout(Some(Duration::from_millis(300)))?;
    receive(
        dir,
        name,
        quota,
        advertised,
        |buf| read_some(session, &mut data, buf, Duration::from_secs(20)),
        || session.active(),
    )
}

// USB and FTP share validation, limits, duplicate checks and atomic publication.
pub(super) fn receive(
    dir: &Path,
    name: &str,
    quota: &mut u64,
    advertised: Option<u64>,
    mut read: impl FnMut(&mut [u8]) -> io::Result<usize>,
    active: impl Fn() -> io::Result<()>,
) -> io::Result<bool> {
    let mut stage = tempfile::Builder::new()
        .prefix(".lukon-")
        .suffix(".part")
        .tempfile_in(dir)?;
    let mut buf = vec![0; 65536];
    let mut size = 0;
    let start = Instant::now();
    loop {
        active()?;
        let n = read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        *quota += n as u64;
        if size > LIMIT || *quota > QUOTA || start.elapsed() > Duration::from_secs(300) {
            return Err(io::Error::other("Transfer limit reached"));
        }
        stage.write_all(&buf[..n])?;
    }
    if size < 256 || advertised.is_some_and(|expected| expected != size) {
        return Err(io::Error::other("Incomplete transfer"));
    }
    stage.as_file().sync_all()?;
    check(stage.as_file_mut(), name)?;
    active()?;
    let destination = dir.join(name);
    if let Ok(meta) = destination.symlink_metadata() {
        if meta.file_type().is_file()
            && same_bytes(stage.as_file_mut(), &mut File::open(&destination)?)?
        {
            return Ok(false);
        }
        return Err(io::Error::other("Name conflict"));
    }
    stage.persist_noclobber(destination).map_err(|e| e.error)?;
    Ok(true)
}
