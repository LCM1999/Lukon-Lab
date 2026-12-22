//! Keeps the Windows editor window in the desktop compositor so windowed VRR
//! modes (NVIDIA G-SYNC and AMD FreeSync) do not flicker when the UI repaints.
//!
//! A normal flip-model swapchain can bypass DWM while the window is focused.
//! The display driver can then treat this input-driven desktop UI as a game,
//! follow its irregular repaint cadence with the refresh rate, and make some
//! panels visibly flicker. A transparent window presenting through a DX12
//! DirectComposition visual is always composed by DWM, so VRR is not engaged.
//!
//! `CALIBRAW_NO_COMPOSITOR_PRESENTATION=1` restores the previous presentation
//! path. The explicit `WGPU_BACKEND`/`WGPU_DX12_PRESENTATION_SYSTEM` overrides
//! and a saved Vulkan choice also keep that path.

use crate::graphics_backend::GraphicsBackend;

/// Set to any value to keep the previous, uncomposed presentation path.
pub(super) const DISABLE_ENV: &str = "CALIBRAW_NO_COMPOSITOR_PRESENTATION";

/// Whether this launch presents through the Windows desktop compositor.
pub(super) fn configure(
    options: &mut eframe::NativeOptions,
    graphics_backend: GraphicsBackend,
) -> bool {
    use eframe::wgpu::{Backends, Dx12SwapchainKind};

    let explicit_path = std::env::var_os(DISABLE_ENV).is_some()
        || std::env::var_os("WGPU_BACKEND").is_some()
        || std::env::var_os("WGPU_DX12_PRESENTATION_SYSTEM").is_some()
        || matches!(graphics_backend, GraphicsBackend::Vulkan);

    let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup
    else {
        return false;
    };
    if explicit_path {
        setup.instance_descriptor.backends = Backends::from_env().unwrap_or(Backends::PRIMARY);
        return false;
    }

    setup.instance_descriptor.backends = Backends::DX12;
    setup
        .instance_descriptor
        .backend_options
        .dx12
        .presentation_system = Dx12SwapchainKind::DxgiFromVisual;
    options.viewport.transparent = Some(true);
    calibraw_core::diagnostics::record(
        "Windows presentation: Direct3D 12 DirectComposition (transparent window), avoiding windowed VRR flicker",
    );
    true
}
