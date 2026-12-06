pub mod camera;
pub mod overlay;
pub mod renderer;
pub mod scene;
pub mod tex;
pub mod track_anim;
pub mod upscale;
#[cfg(not(target_arch = "wasm32"))]
pub mod viewer;

pub(crate) mod shaders_enc {
    include!(concat!(env!("OUT_DIR"), "/shaders_enc.rs"));
}

pub fn crate_ready() -> bool {
    true
}
