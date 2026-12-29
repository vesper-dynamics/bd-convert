//! FFmpeg/LAME process boundary; build a private temporary file then publish no-clobber.
use crate::plan::{Identity, Job};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

const FORMATS: &str = "flac,wav,aiff,mov,mp3,ogg,asf,ape,wv,aac";
fn probe(path: &Path) -> Result<Value, String> {
    let out=Command::new("/usr/bin/ffprobe").args(["-v","error","-protocol_whitelist","file","-format_whitelist",FORMATS,"-show_entries","stream=index,codec_type,codec_name,sample_rate:stream_disposition=attached_pic:format=duration","-of","json"]).arg(path).output().map_err(|e|format!("ffprobe: {e}"))?;
    if !out.status.success() {
        return Err("Could not inspect audio source".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}
fn streams(data: &Value) -> Result<&Vec<Value>, String> {
    data["streams"].as_array().ok_or("No media streams".into())
}
fn duration(data: &Value) -> Option<f64> {
    data["format"]["duration"]
        .as_str()?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.)
}
fn audio(data: &Value) -> Option<&Value> {
    data["streams"]
        .as_array()?
        .iter()
        .find(|s| s["codec_type"] == "audio")
}
fn covers(data: &Value) -> Result<Vec<u64>, String> {
    let mut result = vec![];
    for s in streams(data)? {
        if s["codec_type"] == "video" {
            if s["disposition"]["attached_pic"].as_i64() != Some(1) {
                return Err("Input contains video rather than embedded cover art".into());
            }
            if !matches!(s["codec_name"].as_str(), Some("mjpeg" | "png")) {
                return Err("Unsupported embedded cover format; original preserved".into());
            }
            result.push(s["index"].as_u64().ok_or("Invalid cover index")?);
        }
    }
    Ok(result)
}
pub fn run(
    job: &Job,
    cancel: &Arc<AtomicBool>,
    progress: impl Fn(f32) + Send + 'static,
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    if Identity::read(&job.source)? != job.identity {
        return Err("Source changed since review".into());
    }
    if fs::symlink_metadata(&job.target).is_ok() {
        return Err("Destination now exists; not overwritten".into());
    }
    let data = probe(&job.source)?;
    let input_audio = audio(&data).ok_or("No audio stream")?;
    let rate = input_audio["sample_rate"]
        .as_str()
        .ok_or("Unknown sample rate")?
        .parse::<u32>()
        .map_err(|_| "Invalid sample rate")?;
    let pictures = covers(&data)?;
    let seconds = duration(&data).ok_or("Unknown duration")?;
    let parent = job.target.parent().ok_or("Missing output directory")?;
    // TempDir is private (0700); output is never visible under its final name until validated.
    let temp = tempfile::Builder::new()
        .prefix(".bd-convert-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    let candidate = temp.path().join("encoded.mp3");
    let mut cmd = Command::new("/usr/bin/ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-n",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        FORMATS,
        "-i",
    ])
    .arg(&job.source)
    .args(["-map", "0:a:0"]);
    for i in &pictures {
        cmd.args(["-map", &format!("0:{i}")]);
    }
    cmd.args(["-map_metadata", "0", "-c:a", "libmp3lame"])
        .args(job.preset.args());
    // Preserve native MP3 rates; for unsupported FLAC rates choose the nearest supported one.
    let supported = [
        8000_u32, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000,
    ];
    let target_rate = *supported.iter().min_by_key(|n| n.abs_diff(rate)).unwrap();
    cmd.args(["-ar", &target_rate.to_string()]);
    if !pictures.is_empty() {
        cmd.args(["-c:v", "copy", "-disposition:v", "attached_pic"]);
    }
    cmd.args([
        "-id3v2_version",
        "3",
        "-write_id3v1",
        "0",
        "-progress",
        "pipe:1",
        "-nostats",
        "-f",
        "mp3",
    ])
    .arg(&candidate)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("FFmpeg: {e}"))?;
    let reader = BufReader::new(child.stdout.take().ok_or("Missing process progress")?);
    let reader = thread::spawn(move || {
        for line in reader.lines().map_while(Result::ok) {
            if let Some(v) = line
                .strip_prefix("out_time_us=")
                .and_then(|x| x.parse::<f64>().ok())
            {
                progress((v / (seconds * 1_000_000.)).clamp(0., 1.) as f32);
            }
        }
    });
    let stderr = BufReader::new(child.stderr.take().ok_or("Missing process errors")?);
    let errors = thread::spawn(move || {
        let mut tail = String::new();
        for line in stderr.lines().map_while(Result::ok) {
            if tail.len() < 2000 {
                tail.push_str(&line.chars().take(300).collect::<String>());
                tail.push('\n');
            }
        }
        tail
    });
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
        }
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => thread::sleep(Duration::from_millis(40)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    };
    let _ = reader.join();
    let diagnostic = errors.join().unwrap_or_default();
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    if !status.success() {
        return Err(format!("Encoding failed: {diagnostic}"));
    }
    let result = probe(&candidate)?;
    let out_audio = audio(&result).ok_or("Encoded file has no audio")?;
    if out_audio["codec_name"] != "mp3"
        || covers(&result)?.len() != pictures.len()
        || duration(&result).is_none_or(|d| (d - seconds).abs() > 0.3_f64.max(seconds * 0.01))
    {
        return Err("Output verification failed (codec, duration, or cover art)".into());
    }
    if Identity::read(&job.source)? != job.identity {
        return Err("Source changed during conversion".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    fs::File::open(&candidate)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    // Atomic creation: hard_link fails if any file, directory or symlink already occupies target.
    fs::hard_link(&candidate, &job.target)
        .map_err(|e| format!("Destination not published: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Preset, make_plan};
    #[test]
    fn stale_source_and_late_destination_and_cancel_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("reviewed.flac");
        fs::write(&source, b"fixture").unwrap();
        let job = make_plan(std::slice::from_ref(&source), None, Preset::V0)
            .unwrap()
            .jobs
            .remove(0);
        let cancel = Arc::new(AtomicBool::new(true));
        assert_eq!(run(&job, &cancel, |_| {}).unwrap_err(), "Cancelled");
        cancel.store(false, Ordering::Relaxed);
        fs::write(&job.target, b"existing").unwrap();
        assert!(
            run(&job, &cancel, |_| {})
                .unwrap_err()
                .contains("Destination now exists")
        );
        assert_eq!(fs::read(&job.target).unwrap(), b"existing");
        fs::remove_file(&job.target).unwrap();
        fs::write(&source, b"changed source").unwrap();
        assert!(
            run(&job, &cancel, |_| {})
                .unwrap_err()
                .contains("Source changed")
        );
        assert!(!job.target.exists());
    }
}
