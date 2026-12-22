//! Equal-exposure bursts in linear RGB. Every covered sample has the same weight.
use super::alignment::{resample, Alignment, Registration};
use super::raw_loader::validate_raw_dimensions;
use anyhow::{ensure, Result};
use rayon::prelude::*;

/// Online mean on the reference grid. The output buffer doubles as the accumulator.
pub struct MeanStack {
    width: usize,
    height: usize,
    rgb: Vec<[f32; 3]>,
    counts: Vec<u32>,
    frames: u32,
}

impl MeanStack {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let pixels = validate_raw_dimensions(width, height)?;
        Ok(Self {
            width: width as usize,
            height: height as usize,
            rgb: vec![[0.0; 3]; pixels],
            counts: vec![0; pixels],
            frames: 0,
        })
    }

    /// Linear, interleaved RGB. Registration.gain is source brightness / reference
    /// brightness, as in alignment::Registration. No HDR clipping or motion rejection.
    pub fn add(&mut self, rgb: &[f32], registration: Registration) -> Result<()> {
        let Registration { alignment, gain } = registration;
        ensure!(
            rgb.len() == self.rgb.len() * 3,
            "Mean stack dimensions differ"
        );
        ensure!(self.frames < u32::MAX, "Too many frames");
        ensure!(
            alignment.is_finite() && gain.is_finite() && gain > 0.0,
            "Invalid mean stack registration"
        );
        if alignment == Alignment::default() {
            // Tripod and reference frames need no second copy of the input.
            self.rgb
                .par_iter_mut()
                .zip(&mut self.counts)
                .zip(rgb.par_chunks_exact(3))
                .for_each(|((mean, count), p)| accumulate(mean, count, [p[0], p[1], p[2]], gain));
        } else {
            ensure!(self.frames > 0, "First frame must be the reference");
            // Use the same Catmull–Rom sampler as alignment::warp. Read the whole
            // source for each band so taps across band boundaries remain identical.
            let size = (self.width, self.height);
            const BAND_HEIGHT: usize = 64;
            let band = self.width * BAND_HEIGHT;
            for (index, (means, counts)) in self
                .rgb
                .chunks_mut(band)
                .zip(self.counts.chunks_mut(band))
                .enumerate()
            {
                let y0 = (index * BAND_HEIGHT) as f32;
                let warped = resample(
                    size,
                    (self.width, means.len() / self.width),
                    rgb,
                    None,
                    |x, y| alignment.map(x, y + y0),
                );
                for ((mean, count), (p, covered)) in means
                    .iter_mut()
                    .zip(counts)
                    .zip(warped.rgb.into_iter().zip(warped.covered))
                {
                    if covered {
                        accumulate(mean, count, p, gain);
                    }
                }
            }
        }
        self.frames += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<f32>> {
        ensure!(self.frames >= 2, "Select at least two frames");
        ensure!(
            !self.counts.contains(&0),
            "No valid sample at a mean stack pixel"
        );
        Ok(self.rgb.into_flattened())
    }
}

// From mean_n = ((n-1) * mean_(n-1) + x) / n. Subtract in f64 so even
// opposite finite f32 extremes give a finite difference. Reject whole pixels
// to avoid changing the relative channel weights.
fn accumulate(mean: &mut [f32; 3], count: &mut u32, sample: [f32; 3], gain: f32) {
    let corrected = sample.map(|v| v / gain);
    if !corrected.iter().all(|v| v.is_finite()) {
        return;
    }
    *count += 1;
    if *count == 1 {
        *mean = corrected;
        return;
    }
    let n = f64::from(*count);
    for i in 0..3 {
        let old = f64::from(mean[i]);
        let x = f64::from(corrected[i]);
        mean[i] = (old + (x - old) / n) as f32;
    }
}
