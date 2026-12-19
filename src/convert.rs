use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use image::imageops::FilterType;
use image::{ImageFormat, ImageReader};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "jfif", "webp", "bmp", "gif", "ico", "tif", "tiff", "tga", "qoi",
    "heic", "heif", "avif",
];
pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "mpg", "mpeg", "3gp", "ogv", "ts",
];
pub const AUDIO_EXTS: &[&str] = &["mp3", "wav", "ogg", "flac", "m4a", "aac", "wma", "opus"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Image,
    Video,
    Audio,
    Unknown,
}

impl InputKind {
    pub fn from_path(path: &Path) -> Self {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if IMAGE_EXTS.contains(&ext.as_str()) {
            Self::Image
        } else if VIDEO_EXTS.contains(&ext.as_str()) {
            Self::Video
        } else if AUDIO_EXTS.contains(&ext.as_str()) {
            Self::Audio
        } else {
            Self::Unknown
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Fotoğraf",
            Self::Video => "Video",
            Self::Audio => "Ses",
            Self::Unknown => "Diğer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetFormat {
    // Image
    Png,
    Jpg,
    WebP,
    Bmp,
    Ico,
    Tiff,
    Qoi,
    // Video
    Mp4,
    Mp4Small,
    Webm,
    Mkv,
    Gif,
    // Audio
    Mp3,
    Wav,
    Ogg,
    Flac,
    M4a,
}

impl TargetFormat {
    pub const IMAGE_TARGETS: &[TargetFormat] = &[
        Self::WebP,
        Self::Jpg,
        Self::Png,
        Self::Bmp,
        Self::Ico,
        Self::Tiff,
        Self::Qoi,
    ];
    pub const VIDEO_TARGETS: &[TargetFormat] = &[
        Self::Mp4,
        Self::Mp4Small,
        Self::Webm,
        Self::Mkv,
        Self::Gif,
        Self::Mp3,
        Self::Wav,
    ];
    pub const AUDIO_TARGETS: &[TargetFormat] = &[
        Self::Mp3,
        Self::Wav,
        Self::M4a,
        Self::Ogg,
        Self::Flac,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::WebP => "webp",
            Self::Bmp => "bmp",
            Self::Ico => "ico",
            Self::Tiff => "tiff",
            Self::Qoi => "qoi",
            Self::Mp4 | Self::Mp4Small => "mp4",
            Self::Webm => "webm",
            Self::Mkv => "mkv",
            Self::Gif => "gif",
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
            Self::Ogg => "ogg",
            Self::Flac => "flac",
            Self::M4a => "m4a",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpg => "JPG",
            Self::WebP => "WebP",
            Self::Bmp => "BMP",
            Self::Ico => "ICO",
            Self::Tiff => "TIFF",
            Self::Qoi => "QOI",
            Self::Mp4 => "MP4 (H.264)",
            Self::Mp4Small => "MP4 (Küçük)",
            Self::Webm => "WebM",
            Self::Mkv => "MKV",
            Self::Gif => "GIF",
            Self::Mp3 => "MP3 (Ses)",
            Self::Wav => "WAV (Ses)",
            Self::Ogg => "OGG",
            Self::Flac => "FLAC",
            Self::M4a => "M4A",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeOption {
    Original,
    Percent75,
    Percent50,
    Percent25,
    Max1920,
    Max1280,
}

impl ResizeOption {
    pub const ALL: &[ResizeOption] = &[
        Self::Original,
        Self::Percent75,
        Self::Percent50,
        Self::Percent25,
        Self::Max1920,
        Self::Max1280,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Original => "Orijinal",
            Self::Percent75 => "%75",
            Self::Percent50 => "%50",
            Self::Percent25 => "%25",
            Self::Max1920 => "Max 1920px",
            Self::Max1280 => "Max 1280px",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ConvertOptions {
    pub format: TargetFormat,
    pub quality: u8, // 1..=100 for JPG/WebP
    pub resize: ResizeOption,
    pub output_dir: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct ConvertResult {
    pub output_path: PathBuf,
    pub input_size: u64,
    pub output_size: u64,
    pub elapsed: Duration,
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    let exe_name = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        for p in [
            r"C:\msys64\ucrt64\bin\ffmpeg.exe",
            r"C:\msys64\mingw64\bin\ffmpeg.exe",
            r"C:\ffmpeg\bin\ffmpeg.exe",
            r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
    }
    None
}

fn quiet_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn unique_output_path(input: &Path, ext: &str, out_dir: Option<&Path>) -> PathBuf {
    let dir = out_dir
        .or_else(|| input.parent())
        .unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted");
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    let second = dir.join(format!("{stem}_converted.{ext}"));
    if !second.exists() {
        return second;
    }
    for i in 2..=999 {
        let candidate = dir.join(format!("{stem}_converted_{i}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}_converted_new.{ext}"))
}

pub fn convert_file(input: &Path, opts: &ConvertOptions) -> Result<ConvertResult, String> {
    let start = Instant::now();
    let input_size = fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    let output_path = unique_output_path(input, opts.format.extension(), opts.output_dir.as_deref());

    if let Some(parent) = output_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let kind = InputKind::from_path(input);
    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let is_ffmpeg_only_img = matches!(ext.as_str(), "heic" | "heif" | "avif");

    match (kind, opts.format) {
        (InputKind::Image, TargetFormat::Png | TargetFormat::Bmp | TargetFormat::Ico | TargetFormat::Tiff | TargetFormat::Qoi)
            if !is_ffmpeg_only_img =>
        {
            convert_image_native(input, &output_path, opts)?;
        }
        (InputKind::Image, TargetFormat::Jpg) if !is_ffmpeg_only_img => {
            convert_jpeg_native(input, &output_path, opts)?;
        }
        (InputKind::Image, TargetFormat::WebP) if !is_ffmpeg_only_img => {
            // Use ffmpeg for lossy WebP with quality slider when available, else native lossless WebP.
            if convert_with_ffmpeg(input, &output_path, opts, kind).is_err() {
                convert_image_native(input, &output_path, opts)?;
            }
        }
        _ => {
            convert_with_ffmpeg(input, &output_path, opts, kind)?;
        }
    }

    let output_size = fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ConvertResult {
        output_path,
        input_size,
        output_size,
        elapsed: start.elapsed(),
    })
}

fn load_and_resize_image(input: &Path, resize: ResizeOption) -> Result<image::DynamicImage, String> {
    let mut img = ImageReader::open(input)
        .map_err(|e| format!("Dosya açılamadı: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("Format algılanamadı: {e}"))?
        .decode()
        .map_err(|e| format!("Görsel okunamadı: {e}"))?;

    let (w, h) = (img.width(), img.height());
    let target = match resize {
        ResizeOption::Original => None,
        ResizeOption::Percent75 => Some(((w as f32 * 0.75).round() as u32, (h as f32 * 0.75).round() as u32)),
        ResizeOption::Percent50 => Some(((w as f32 * 0.50).round() as u32, (h as f32 * 0.50).round() as u32)),
        ResizeOption::Percent25 => Some(((w as f32 * 0.25).round() as u32, (h as f32 * 0.25).round() as u32)),
        ResizeOption::Max1920 if w > 1920 || h > 1920 => Some(fit_within(w, h, 1920)),
        ResizeOption::Max1280 if w > 1280 || h > 1280 => Some(fit_within(w, h, 1280)),
        _ => None,
    };

    if let Some((nw, nh)) = target {
        img = img.resize_exact(nw.max(1), nh.max(1), FilterType::Lanczos3);
    }
    Ok(img)
}

fn fit_within(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let scale = max_side as f32 / w.max(h) as f32;
    ((w as f32 * scale).round() as u32, (h as f32 * scale).round() as u32)
}

fn convert_image_native(input: &Path, output: &Path, opts: &ConvertOptions) -> Result<(), String> {
    let mut img = load_and_resize_image(input, opts.resize)?;
    let fmt = match opts.format {
        TargetFormat::Png => ImageFormat::Png,
        TargetFormat::WebP => ImageFormat::WebP,
        TargetFormat::Bmp => ImageFormat::Bmp,
        TargetFormat::Ico => {
            if img.width() > 256 || img.height() > 256 {
                let (nw, nh) = fit_within(img.width(), img.height(), 256);
                img = img.resize_exact(nw.max(1), nh.max(1), FilterType::Lanczos3);
            }
            ImageFormat::Ico
        }
        TargetFormat::Tiff => ImageFormat::Tiff,
        TargetFormat::Qoi => ImageFormat::Qoi,
        _ => return Err("Desteklenmeyen native format".to_string()),
    };
    img.save_with_format(output, fmt)
        .map_err(|e| format!("Kaydedilemedi: {e}"))
}

fn convert_jpeg_native(input: &Path, output: &Path, opts: &ConvertOptions) -> Result<(), String> {
    let img = load_and_resize_image(input, opts.resize)?.to_rgb8();
    let file = fs::File::create(output).map_err(|e| format!("Dosya oluşturulamadı: {e}"))?;
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(file, opts.quality.clamp(1, 100));
    encoder
        .encode_image(&img)
        .map_err(|e| format!("JPG kaydedilemedi: {e}"))
}

fn convert_with_ffmpeg(
    input: &Path,
    output: &Path,
    opts: &ConvertOptions,
    kind: InputKind,
) -> Result<(), String> {
    let ffmpeg = find_ffmpeg().ok_or_else(|| "ffmpeg bulunamadı (C:\\msys64\\ucrt64\\bin\\ffmpeg.exe).".to_string())?;
    let mut cmd = quiet_cmd(&ffmpeg);
    cmd.args(["-y", "-v", "error", "-i"]).arg(input);

    // Resize filter for images & videos
    let scale_filter = match opts.resize {
        ResizeOption::Original => None,
        ResizeOption::Percent75 => Some("scale=trunc(iw*0.75/2)*2:trunc(ih*0.75/2)*2".to_string()),
        ResizeOption::Percent50 => Some("scale=trunc(iw*0.50/2)*2:trunc(ih*0.50/2)*2".to_string()),
        ResizeOption::Percent25 => Some("scale=trunc(iw*0.25/2)*2:trunc(ih*0.25/2)*2".to_string()),
        ResizeOption::Max1920 => Some("scale='if(gt(iw,1920),1920,trunc(iw/2)*2)':-2".to_string()),
        ResizeOption::Max1280 => Some("scale='if(gt(iw,1280),1280,trunc(iw/2)*2)':-2".to_string()),
    };

    match opts.format {
        TargetFormat::WebP => {
            if let Some(vf) = scale_filter {
                cmd.args(["-vf", &vf]);
            }
            cmd.args(["-quality", &opts.quality.to_string()]);
        }
        TargetFormat::Jpg => {
            if let Some(vf) = scale_filter {
                cmd.args(["-vf", &vf]);
            }
            let qv = (((100 - opts.quality.clamp(1, 100)) as f32 / 100.0) * 30.0).round() as u32 + 1;
            cmd.args(["-q:v", &qv.to_string()]);
        }
        TargetFormat::Png | TargetFormat::Bmp | TargetFormat::Tiff => {
            if let Some(vf) = scale_filter {
                cmd.args(["-vf", &vf]);
            }
            if kind == InputKind::Image {
                cmd.args(["-frames:v", "1"]);
            }
        }
        TargetFormat::Mp4 => {
            if let Some(vf) = scale_filter {
                cmd.args(["-vf", &vf]);
            }
            cmd.args(["-c:v", "libx264", "-preset", "fast", "-crf", "23", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"]);
        }
        TargetFormat::Mp4Small => {
            if let Some(vf) = scale_filter {
                cmd.args(["-vf", &vf]);
            } else {
                cmd.args(["-vf", "scale='if(gt(iw,1280),1280,trunc(iw/2)*2)':-2"]);
            }
            cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "28", "-c:a", "aac", "-b:a", "96k", "-movflags", "+faststart"]);
        }
        TargetFormat::Webm => {
            if let Some(vf) = scale_filter {
                cmd.args(["-vf", &vf]);
            }
            cmd.args(["-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-c:a", "libopus"]);
        }
        TargetFormat::Mkv => {
            if let Some(vf) = scale_filter {
                cmd.args(["-vf", &vf]);
            }
            cmd.args(["-c:v", "libx264", "-preset", "fast", "-crf", "22", "-c:a", "aac", "-b:a", "160k"]);
        }
        TargetFormat::Gif => {
            let vf = match opts.resize {
                ResizeOption::Original => "fps=12,scale=trunc(iw/2)*2:-1:flags=lanczos".to_string(),
                ResizeOption::Percent75 => "fps=12,scale=trunc(iw*0.75/2)*2:-1:flags=lanczos".to_string(),
                ResizeOption::Percent50 => "fps=12,scale=trunc(iw*0.5/2)*2:-1:flags=lanczos".to_string(),
                ResizeOption::Percent25 => "fps=12,scale=trunc(iw*0.25/2)*2:-1:flags=lanczos".to_string(),
                ResizeOption::Max1920 => "fps=12,scale='min(1920,iw)':-1:flags=lanczos".to_string(),
                ResizeOption::Max1280 => "fps=12,scale='min(1280,iw)':-1:flags=lanczos".to_string(),
            };
            cmd.args(["-vf", &vf]);
        }
        TargetFormat::Mp3 => {
            cmd.args(["-vn", "-c:a", "libmp3lame", "-q:a", "2"]);
        }
        TargetFormat::Wav => {
            cmd.args(["-vn", "-c:a", "pcm_s16le"]);
        }
        TargetFormat::Ogg => {
            cmd.args(["-vn", "-c:a", "libvorbis", "-q:a", "5"]);
        }
        TargetFormat::Flac => {
            cmd.args(["-vn", "-c:a", "flac"]);
        }
        TargetFormat::M4a => {
            cmd.args(["-vn", "-c:a", "aac", "-b:a", "192k"]);
        }
        TargetFormat::Ico | TargetFormat::Qoi => {
            return Err("Bu format için önce PNG'ye dönüştürün.".to_string());
        }
    }

    cmd.arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let out = cmd
        .output()
        .map_err(|e| format!("ffmpeg çalıştırılamadı: {e}"))?;

    if !out.status.success() {
        let _ = fs::remove_file(output);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg = stderr
            .lines()
            .next()
            .unwrap_or("ffmpeg dönüştürme hatası");
        return Err(msg.to_string());
    }
    Ok(())
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
