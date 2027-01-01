mod cosmic_text_system;
mod wgpu_atlas;
mod wgpu_context;
mod wgpu_renderer;

pub mod vibe_shader {
    use std::sync::Mutex;

    use bytemuck::{Pod, Zeroable};

    /// Exact IEEE-754 sentinel HSLA coordinates identifying vibe shader quads in `shaders.wgsl`.
    pub const VIBE_SENTINEL_H: f32 = 0.8125; // 13 / 16
    pub const VIBE_SENTINEL_S: f32 = 1.0;
    pub const VIBE_SENTINEL_L: f32 = 0.5;
    pub const VIBE_SENTINEL_A_HERO: f32 = 0.015625; // 1 / 64
    pub const VIBE_SENTINEL_A_BACKDROP: f32 = 0.03125; // 2 / 64
    pub const VIBE_SENTINEL_A_EQ: f32 = 0.046875; // 3 / 64

    /// 64-byte uniform block embedded in `GlobalParams`.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Pod, Zeroable)]
    pub struct VibeShaderParams {
        pub time: f32,
        pub style: f32,
        pub intensity: f32,
        pub dither: f32,
        pub track_color: [f32; 3],
        pub bass: f32,
        pub lumen_color: [f32; 3],
        pub bass_punch: f32,
        pub mid: f32,
        pub energy: f32,
        pub is_playing: f32,
        pub _pad: f32,
    }

    impl Default for VibeShaderParams {
        fn default() -> Self {
            Self {
                time: 0.0,
                style: 3.0, // Mercury
                intensity: 1.0,
                dither: 1.0,
                track_color: [0.1686, 0.1451, 0.5765], // #2b2593
                bass: 0.0,
                lumen_color: [0.6824, 0.6824, 1.0000], // #aeaeff
                bass_punch: 0.0,
                mid: 0.0,
                energy: 0.0,
                is_playing: 0.0,
                _pad: 0.0,
            }
        }
    }

    static PARAMS: Mutex<VibeShaderParams> = Mutex::new(VibeShaderParams {
        time: 0.0,
        style: 3.0,
        intensity: 1.0,
        dither: 1.0,
        track_color: [0.1686, 0.1451, 0.5765], // #2b2593
        bass: 0.0,
        lumen_color: [0.6824, 0.6824, 1.0000], // #aeaeff
        bass_punch: 0.0,
        mid: 0.0,
        energy: 0.0,
        is_playing: 0.0,
        _pad: 0.0,
    });

    /// Updates the GPU shader uniforms used on the next wgpu frame.
    pub fn set_vibe_params(params: VibeShaderParams) {
        if let Ok(mut guard) = PARAMS.lock() {
            *guard = params;
        }
    }

    pub(crate) fn get_vibe_params() -> VibeShaderParams {
        PARAMS
            .lock()
            .map(|g| *g)
            .unwrap_or_else(|e| *e.into_inner())
    }
}

pub use cosmic_text_system::*;
pub use vibe_shader::{
    VIBE_SENTINEL_A_BACKDROP, VIBE_SENTINEL_A_EQ, VIBE_SENTINEL_A_HERO, VIBE_SENTINEL_H,
    VIBE_SENTINEL_L, VIBE_SENTINEL_S, VibeShaderParams, set_vibe_params,
};
pub use wgpu;
pub use wgpu_atlas::*;
pub use wgpu_context::*;
#[cfg(all(
    not(target_family = "wasm"),
    any(test, feature = "bench-support", feature = "test-support")
))]
pub use wgpu_renderer::WgpuHeadlessRenderer;
pub use wgpu_renderer::{GpuContext, WgpuRenderer, WgpuSurfaceConfig};
