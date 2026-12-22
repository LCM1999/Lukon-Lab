//! Offline camera checks and burst processing using the same loaders as the library.
use anyhow::{bail, ensure, Context, Result};
use calibraw_core::pipeline::raw_loader::{load_raw_file, refused_format, RefusedFormat};
use calibraw_gpu::pipeline::{stack_mean, MergeOptions};
use calibraw_gpu::{request_headless_device, wgpu, HeadlessAdapter, HeadlessDeviceRequest};
use std::path::{Path, PathBuf};

const USAGE: &str =
    "Lukon Lab\n  lukon probe RAW...\n  lukon mean [--tripod] NEW.tif PHOTO PHOTO...";

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    let paths = args.map(PathBuf::from).collect::<Vec<_>>();
    match command.as_deref().and_then(|s| s.to_str()) {
        Some("probe") if !paths.is_empty() => {
            let mut failed = 0;
            for path in &paths {
                if let Err(error) = probe(path) {
                    failed += 1;
                    eprintln!("{}: {error:#}", path.display());
                }
            }
            ensure!(
                failed == 0,
                "{failed} file(s) did not yield a sensor mosaic"
            );
        }
        Some("mean") => {
            let tripod = paths.first().is_some_and(|p| p == Path::new("--tripod"));
            let paths = &paths[usize::from(tripod)..];
            ensure!(paths.len() >= 3, "{USAGE}");
            mean(&paths[0], &paths[1..], !tripod)?;
        }
        Some("--help" | "-h") | None => println!("{USAGE}"),
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

fn probe(path: &Path) -> Result<()> {
    let raw = match load_raw_file(path) {
        Err(e) if refused_format(&e) == Some(RefusedFormat::NikonHighEfficiency) => {
            bail!("Nikon HE/HE* is unsupported. Use lossless compressed NEF.")
        }
        result => result?,
    };
    ensure!(
        !raw.is_pre_demosaiced_raster(),
        "Raster or linear file, no sensor mosaic"
    );
    let samples = &raw.raw_pixels;
    ensure!(
        samples.len() as u64 == u64::from(raw.width) * u64::from(raw.height),
        "Unexpected sample count"
    );
    let (min, max) = samples
        .iter()
        .fold((u16::MAX, 0), |(lo, hi), &s| (lo.min(s), hi.max(s)));
    ensure!(min < max, "Sensor samples are constant or empty");
    println!(
        "{}: {} {}  {}x{}  {:?}  {} samples  range {min}..{max}",
        path.display(),
        raw.camera_make,
        raw.camera_model,
        raw.width,
        raw.height,
        raw.cfa_kind,
        samples.len()
    );
    Ok(())
}

fn mean(output: &Path, paths: &[PathBuf], align: bool) -> Result<()> {
    ensure!(
        output
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("tif") || s.eq_ignore_ascii_case("tiff")),
        "Output must be TIFF"
    );
    ensure!(!output.try_exists()?, "Output already exists");
    let gpu = request_headless_device(&HeadlessDeviceRequest {
        label: "Lukon Lab burst",
        adapter: HeadlessAdapter::PreferredOrSoftware(wgpu::PowerPreference::HighPerformance),
        texture_dimension: 0,
    })?;
    let merged = stack_mean(
        &gpu.device,
        &gpu.queue,
        paths,
        MergeOptions {
            align,
            ..Default::default()
        },
        None,
        None,
        |step| {
            eprintln!("{step}");
            true
        },
    )?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    merged.write_tiff(staged.as_file_mut())?;
    staged.as_file().sync_all()?;
    staged
        .persist_noclobber(output)
        .context("Publish a new TIFF")?;
    println!("{}  {}x{}", output.display(), merged.width, merged.height);
    Ok(())
}
