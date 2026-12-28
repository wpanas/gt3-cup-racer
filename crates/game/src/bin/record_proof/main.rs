//! Entry point for the headless deterministic MP4 proof-video recorder (`record_proof`).

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod audio;
#[cfg(not(target_arch = "wasm32"))]
mod cli;
#[cfg(not(target_arch = "wasm32"))]
mod encoder;
#[cfg(not(target_arch = "wasm32"))]
mod headless;
#[cfg(not(target_arch = "wasm32"))]
mod overlay;
#[cfg(not(target_arch = "wasm32"))]
mod scenario;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    run()
}

#[cfg(not(target_arch = "wasm32"))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::PathBuf;

    let Some(cfg) = cli::parse_args().map_err(|e| format!("Argument error: {e}"))? else {
        return Ok(());
    };

    if let Some(ref poster) = cfg.poster {
        encoder::ensure_parent_dir(poster)?;
    }

    let total_frames = (cfg.duration * cfg.fps as f32).round().max(1.0) as usize;
    let midpoint_frame = total_frames / 2;

    let (session, driver) = scenario::build_initial_session_and_driver(&cfg);
    let (mut headless, target_handle) = headless::HeadlessApp::new(&cfg, session, driver);

    // Warmup frames ensure shaders, shadows, UI layout, and font atlases are ready.
    // In poster-only mode, defer GPU rasterization until the final captured frame so
    // software Vulkan (lavapipe) renders only the single frame saved to disk.
    headless.set_sim_active(false);
    headless.set_render_enabled(!cfg.poster_only);
    headless.update_and_wait();
    headless.update_and_wait();

    if cfg.poster_only {
        headless.capture_poster(&target_handle, &cfg, total_frames)?;
        if let Some(ref poster) = cfg.poster {
            let driver = headless.driver();
            println!(
                "Poster saved: {} | {}x{} | {} frames ({:.2}s) | peak speed {:.1} km/h | peak rear slip {:.1} deg",
                poster.display(),
                cfg.width,
                cfg.height,
                total_frames,
                cfg.duration,
                driver.peak_speed_kmh,
                driver.peak_rear_slip_deg,
            );
        }
        return Ok(());
    }

    encoder::ensure_parent_dir(&cfg.out)?;

    let tmp_video = PathBuf::from(format!("{}.tmp_video.mp4", cfg.out.display()));
    let tmp_audio = PathBuf::from(format!("{}.tmp_audio.pcm", cfg.out.display()));
    let _temp_guard = if cfg.audio {
        encoder::TempFileGuard::new(vec![tmp_video.clone(), tmp_audio.clone()])
    } else {
        encoder::TempFileGuard::new(Vec::new())
    };

    let video_target = if cfg.audio { &tmp_video } else { &cfg.out };
    let video_encoder = encoder::VideoEncoder::spawn(
        cfg.width,
        cfg.height,
        cfg.fps,
        cfg.crf,
        video_target,
        total_frames,
    )?;

    let final_captured = headless.capture_frames(
        &target_handle,
        &cfg,
        total_frames,
        midpoint_frame,
        video_encoder.sender(),
    );
    video_encoder.finish()?;

    if final_captured != total_frames {
        if !cfg.audio {
            let _ = std::fs::remove_file(&cfg.out);
        }
        return Err(format!(
            "Captured {final_captured} of {total_frames} frames; proof clip incomplete"
        )
        .into());
    }

    if cfg.audio {
        encoder::mux_audio(&tmp_video, &tmp_audio, &cfg.out, headless.audio_samples())?;
    }

    encoder::print_summary(&cfg, total_frames, headless.driver())
}
