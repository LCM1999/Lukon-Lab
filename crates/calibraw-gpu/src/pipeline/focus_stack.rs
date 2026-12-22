//! Focus and mean stacking of RAW frames into a floating-point master, or of rendered photos into
//! a 16-bit one ([`super::raw_merge::MergeSourceKind::master_samples`]).
use super::raw_merge::{
    ensure_distinct_sources, merge_sources, MergeOptions, MergeSource, MergedImage, RasterSources,
    SourceDenoiser,
};
use super::*;
use anyhow::{ensure, Context, Result};
use calibraw_core::pipeline::focus_stack::FocusStack;
use calibraw_core::pipeline::mean_stack::MeanStack;
use std::path::PathBuf;
use std::sync::Arc;

/// Frames are taken in file name order, the focus order of a camera's bracket; the middle
/// one is the reference, which halves the largest focus-breathing difference to align.
/// `options.reject_motion` does not apply: a stack takes each detail from one frame.
/// `denoise`, when given, AI-denoises every source.
/// The callback reports progress and returns false to cancel between frames/tiles.
pub fn stack_focus(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    paths: &[PathBuf],
    options: MergeOptions,
    denoise: Option<&mut SourceDenoiser>,
    program_prewarm: Option<Arc<GpuProgramPrewarm>>,
    progress: impl FnMut(String) -> bool,
) -> Result<MergedImage> {
    stack_frames(
        device,
        queue,
        paths,
        options,
        denoise,
        program_prewarm,
        progress,
        |w, h| Ok(Stack::Focus(FocusStack::new(w, h)?)),
    )
}

/// Average a same-exposure burst. Movement remains visible as trails. Only the
/// reference registration and the accumulator persist between developed frames.
pub fn stack_mean(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    paths: &[PathBuf],
    options: MergeOptions,
    denoise: Option<&mut SourceDenoiser>,
    program_prewarm: Option<Arc<GpuProgramPrewarm>>,
    progress: impl FnMut(String) -> bool,
) -> Result<MergedImage> {
    stack_frames(
        device,
        queue,
        paths,
        options,
        denoise,
        program_prewarm,
        progress,
        |w, h| Ok(Stack::Mean(MeanStack::new(w, h)?)),
    )
}

enum Stack {
    Focus(FocusStack),
    Mean(MeanStack),
}

#[allow(clippy::too_many_arguments)]
fn stack_frames(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    paths: &[PathBuf],
    options: MergeOptions,
    denoise: Option<&mut SourceDenoiser>,
    program_prewarm: Option<Arc<GpuProgramPrewarm>>,
    mut progress: impl FnMut(String) -> bool,
    create: impl Fn(u32, u32) -> Result<Stack>,
) -> Result<MergedImage> {
    ensure_distinct_sources(paths, "frame")?;
    let mut frames: Vec<_> = paths
        .iter()
        .map(|path| MergeSource {
            path,
            exposure: 1.0,
            light: 1.0,
        })
        .collect();
    frames.sort_by(|a, b| a.path.cmp(b.path));
    let reference_index = frames.len() / 2;
    frames.swap(0, reference_index);
    let mut stack = None;
    let camera = merge_sources(
        device,
        queue,
        &frames,
        options,
        denoise,
        program_prewarm,
        RasterSources::Accept,
        "frame",
        &mut progress,
        |camera, frame| {
            let stack = match &mut stack {
                Some(stack) => stack,
                None => stack.insert(create(camera.width, camera.height)?),
            };
            match stack {
                Stack::Focus(s) => s.add(frame.rgb, frame.registration),
                Stack::Mean(s) => s.add(frame.rgb, frame.registration),
            }
        },
    )?;
    ensure!(
        progress("Preparing floating-point master".to_owned()),
        "Merge cancelled"
    );
    let rgb = match stack.context("Stack is empty")? {
        Stack::Focus(s) => s.finish()?,
        Stack::Mean(s) => s.finish()?,
    };
    Ok(camera.finish(rgb))
}
