pub mod anim;
pub mod binxml;
pub mod crypto;
pub mod krp;
pub mod reobject;
pub mod rho;
pub mod vfs;

pub use binxml::{BinXmlNode, PkArchiveEntry, PkManifest};
pub use krp::KrpArchive;
pub use reobject::{
    AlphaPropData, FogPropData, KeyTrack, MeshData, MorphTargetData, MtlPropData, ReNode,
    ReObject, ReObjectError, ReObjectKind, TexPropData, ToRoadSection, TontrollerBase,
    TontrollerKey, ToonPropData, ToonRigidData, ToonSkinnedData, parse_reobject,
};
pub use rho::{RhoArchive, RhoDir, RhoError, RhoFileEntry, RhoFileType};
pub use vfs::{MountedPack, PackArchive, Vfs};
#[cfg(not(target_arch = "wasm32"))]
pub use vfs::{default_data_dir, default_test_output_dir, workspace_root};

pub fn crate_ready() -> bool {
    true
}
