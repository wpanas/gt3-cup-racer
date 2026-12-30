//! Runtime car spawning, material, hot-reload, and transform-sync exports.

mod components;
mod ghost;
mod hot_reload;
mod materials;
mod spawn;
mod sync;

pub use components::{
    BrakeGlowDecal, BrakeGlowLight, BrakeLightMaterial, CarBodyTilt, ExhaustFlame, FrontWheelPivot,
    GhostCarRoot, GhostCarTilt, HeadlightBeamDecal, HeadlightSpotLight, PlayerCarRoot, WheelSpin,
};
pub use ghost::{spawn_ghost_car, spawn_ghost_car_with_design};
pub use hot_reload::{
    CarDesignHotReload, handle_pending_car_switch_system, poll_car_design_hot_reload_system,
    respawn_cars_with_design,
};
pub use materials::{
    BRAKE_GLOW_INTENSITY, apply_brake_lens, apply_brake_lens_colors, gt_metallic_paint_material,
    gt_metallic_paint_material_from_design,
};
pub use spawn::{spawn_player_car, spawn_player_car_with_atmosphere, spawn_player_car_with_design};
pub use sync::{
    sync_ghost_car, sync_player_car, sync_spawned_ghost_pose_system,
    sync_spawned_player_pose_system,
};
