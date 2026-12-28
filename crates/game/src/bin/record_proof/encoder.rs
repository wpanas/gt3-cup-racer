//! Parallel `ffmpeg` H.264 MP4 frame pipe and ordered frame writer for `record_proof`.

use std::collections::BTreeMap;
use std::error::Error;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;

use game::audio::SAMPLE_RATE;

use crate::cli::CliConfig;
use crate::scenario::ProofDriver;

pub(crate) struct TempFileGuard(Vec<PathBuf>);

impl TempFileGuard {
    pub(crate) fn new(paths: Vec<PathBuf>) -> Self {
        Self(paths)
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(crate) fn ensure_parent_dir(path: &Path) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn write_ordered_frames<W: Write>(
    rx: &mpsc::Receiver<(usize, Vec<u8>)>,
    writer: &mut W,
    total_frames: usize,
) -> Result<(), String> {
    let mut next_frame = 0usize;
    let mut pending: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    while next_frame < total_frames {
        let Ok((idx, bytes)) = rx.recv() else {
            break;
        };
        pending.insert(idx, bytes);
        while let Some(buf) = pending.remove(&next_frame) {
            writer
                .write_all(&buf)
                .map_err(|e| format!("Failed writing frame {next_frame} to ffmpeg: {e}"))?;
            next_frame += 1;
        }
    }
    while let Some(buf) = pending.remove(&next_frame) {
        writer
            .write_all(&buf)
            .map_err(|e| format!("Failed writing frame {next_frame} to ffmpeg: {e}"))?;
        next_frame += 1;
    }
    writer
        .flush()
        .map_err(|e| format!("Failed flushing ffmpeg stdin: {e}"))?;
    Ok(())
}

pub(crate) struct VideoEncoder {
    ffmpeg: Child,
    tx: Option<mpsc::SyncSender<(usize, Vec<u8>)>>,
    writer_handle: JoinHandle<Result<(), String>>,
}

impl VideoEncoder {
    pub(crate) fn spawn(
        width: u32,
        height: u32,
        fps: u32,
        crf: u8,
        video_target: &Path,
        total_frames: usize,
    ) -> Result<Self, Box<dyn Error>> {
        let video_size = format!("{width}x{height}");
        let fps_str = fps.to_string();
        let crf_str = crf.to_string();
        let mut ffmpeg = Command::new("ffmpeg")
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
                &video_size,
                "-framerate",
                &fps_str,
                "-i",
                "-",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-crf",
                &crf_str,
                "-preset",
                "fast",
                "-movflags",
                "+faststart",
            ])
            .arg(video_target)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to spawn ffmpeg (is ffmpeg installed?): {e}"))?;

        let mut stdin = ffmpeg
            .stdin
            .take()
            .ok_or("Failed to open ffmpeg stdin pipe")?;

        let (tx, rx) = mpsc::sync_channel::<(usize, Vec<u8>)>(4);
        let writer_handle = std::thread::spawn(move || {
            let res = write_ordered_frames(&rx, &mut stdin, total_frames);
            drop(stdin);
            res
        });

        Ok(Self {
            ffmpeg,
            tx: Some(tx),
            writer_handle,
        })
    }

    pub(crate) fn sender(&self) -> mpsc::SyncSender<(usize, Vec<u8>)> {
        self.tx
            .as_ref()
            .expect("VideoEncoder sender requested after finish")
            .clone()
    }

    pub(crate) fn finish(mut self) -> Result<(), Box<dyn Error>> {
        drop(self.tx.take());
        let writer_res = self
            .writer_handle
            .join()
            .map_err(|_| "Video writer thread panicked".to_string())?;
        writer_res?;

        let status = self.ffmpeg.wait()?;
        if !status.success() {
            return Err(format!("ffmpeg exited with status {status}").into());
        }
        Ok(())
    }
}

pub(crate) fn mux_audio(
    tmp_video: &Path,
    tmp_audio: &Path,
    out: &Path,
    samples: &[f32],
) -> Result<(), Box<dyn Error>> {
    {
        let file = std::fs::File::create(tmp_audio)?;
        let mut writer = BufWriter::new(file);
        for &sample in samples {
            writer.write_all(&sample.to_le_bytes())?;
        }
        writer.flush()?;
    }

    let mux_status = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(tmp_video)
        .args([
            "-f",
            "f32le",
            "-ar",
            &SAMPLE_RATE.to_string(),
            "-ac",
            "2",
            "-i",
        ])
        .arg(tmp_audio)
        .args([
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-shortest",
            "-movflags",
            "+faststart",
        ])
        .arg(out)
        .status()
        .map_err(|e| format!("Failed to spawn ffmpeg for audio muxing: {e}"))?;

    if !mux_status.success() {
        return Err(format!("ffmpeg audio mux exited with status {mux_status}").into());
    }
    Ok(())
}

pub(crate) fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}

pub(crate) fn print_summary(
    cfg: &CliConfig,
    total_frames: usize,
    driver: &ProofDriver,
) -> Result<(), Box<dyn Error>> {
    let file_bytes = std::fs::metadata(&cfg.out)?.len();
    let size_label = format_file_size(file_bytes);

    println!(
        "Proof recorded: {} | {}x{} @ {} fps | {} frames ({:.1}s) | {} | peak speed {:.1} km/h | peak rear slip {:.1} deg",
        cfg.out.display(),
        cfg.width,
        cfg.height,
        cfg.fps,
        total_frames,
        cfg.duration,
        size_label,
        driver.peak_speed_kmh,
        driver.peak_rear_slip_deg,
    );
    if let Some(ref poster) = cfg.poster {
        println!("Poster saved: {}", poster.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_ordered_frames_reassembles_out_of_order_frames() -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        tx.send((2, vec![2, 2]))
            .map_err(|e| format!("send 2 failed: {e}"))?;
        tx.send((0, vec![0, 0]))
            .map_err(|e| format!("send 0 failed: {e}"))?;
        tx.send((1, vec![1, 1]))
            .map_err(|e| format!("send 1 failed: {e}"))?;
        drop(tx);

        let mut out = Vec::new();
        write_ordered_frames(&rx, &mut out, 3)?;
        assert_eq!(out, vec![0, 0, 1, 1, 2, 2]);
        Ok(())
    }

    #[test]
    fn write_ordered_frames_handles_early_disconnect() -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        tx.send((0, vec![7]))
            .map_err(|e| format!("send 0 failed: {e}"))?;
        drop(tx);

        let mut out = Vec::new();
        write_ordered_frames(&rx, &mut out, 3)?;
        assert_eq!(out, vec![7]);
        Ok(())
    }

    #[test]
    fn format_file_size_formats_kb_and_mb() {
        assert_eq!(format_file_size(2048), "2.0 KB");
        assert_eq!(format_file_size(2 * 1024 * 1024), "2.00 MB");
    }

    #[test]
    fn temp_file_guard_removes_existing_files_on_drop() -> Result<(), Box<dyn Error>> {
        let dir = std::env::temp_dir().join("record_proof_guard_test");
        std::fs::create_dir_all(&dir)?;
        let existing = dir.join("temp_existing.bin");
        let missing = dir.join("temp_missing.bin");
        std::fs::write(&existing, b"hello")?;

        {
            let _guard = TempFileGuard::new(vec![existing.clone(), missing.clone()]);
            assert!(existing.exists());
        }

        assert!(!existing.exists());
        assert!(!missing.exists());
        let _ = std::fs::remove_dir(&dir);
        Ok(())
    }
}
