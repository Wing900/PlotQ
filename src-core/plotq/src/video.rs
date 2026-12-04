use crate::{AppError, Canvas};
use mp4::{AvcConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig};
use openh264::{
    OpenH264API, Timestamp,
    encoder::*,
    formats::{RgbaSliceU8, YUVBuffer},
};
use plotq_core::render::{FrameReadback, ReadbackProfile};
use std::time::{Duration, Instant};
use std::{fs::File, io::BufWriter, path::Path};

/// CPU wall-clock phases of one capture, available through video-diagnostics.
#[derive(Clone, Copy, Debug, Default)]
pub struct VideoCaptureTiming {
    /// Readback and synchronization, including any preceding unfinished GPU draw.
    pub readback_wait: Duration,
    /// Detailed CPU phases and optional GPU timestamps, excluding their resolve overhead.
    pub readback_profile: ReadbackProfile,
    /// RGBA8 to YUV420 conversion.
    pub conversion: Duration,
    /// H.264 encoding.
    pub encoding: Duration,
    /// NAL packaging and MP4 sample writes; final flush is measured by the caller.
    pub packetize_write: Duration,
}
/// Diagnostic-only probes. Spinning uses CPU time; timestamp mode changes synchronization.
#[derive(Clone, Copy, Debug, Default)]
pub struct VideoCaptureProbe {
    /// Poll the copy fence without a blocking sleep; never enabled by normal capture.
    pub spin_wait: bool,
    /// Read GPU draw/copy ranges after Canvas::render_profiled.
    pub gpu_timestamps: bool,
}
#[inline]
fn lap(clock: &mut Option<Instant>) -> Duration {
    clock.as_mut().map_or(Duration::ZERO, |previous| {
        let now = Instant::now();
        let elapsed = now.duration_since(*previous);
        *previous = now;
        elapsed
    })
}

pub use openh264::encoder::Complexity as VideoComplexity;
/// Fixed-size H.264/MP4 output options. No simulation or wall-clock timing.
#[derive(Clone, Copy, Debug)]
pub struct VideoOptions {
    /// Even physical pixel dimensions, up to 3840×2160 or portrait equivalent.
    pub size: [u32; 2],
    /// Playback frame rate, 1..=240; independent of the user's simulation step.
    pub fps: u32,
    /// QP bound, 0..=51: lower means finer quantization and larger files.
    pub quantizer: u8,
    /// CPU effort; Low favors speed, High favors compression effort.
    pub complexity: VideoComplexity,
}
impl Default for VideoOptions {
    fn default() -> Self {
        Self {
            size: [1920, 1080],
            fps: 60,
            quantizer: 20,
            complexity: VideoComplexity::Medium,
        }
    }
}
/// Successfully finalized video. Duration is frames / fps seconds.
#[derive(Debug)]
pub struct VideoSummary {
    /// Number of written samples.
    pub frames: u32,
    /// Fixed output parameters.
    pub options: VideoOptions,
}
/// Passive, synchronous writer. `capture` appends exactly one current canvas frame.
/// Explicit `finish` is required; dropping an unfinished writer leaves a partial file.
pub struct VideoWriter {
    options: VideoOptions,
    encoder: Encoder,
    muxer: Mp4Writer<BufWriter<File>>,
    reader: FrameReadback,
    yuv: YUVBuffer,
    sample: Vec<u8>,
    frames: u32,
    failed: bool,
}
impl VideoWriter {
    /// Create a new file without overwriting an existing path. No frames are captured here.
    pub fn new(path: impl AsRef<Path>, options: VideoOptions) -> Result<Self, AppError> {
        let [w, h] = options.size;
        if w == 0
            || h == 0
            || w % 2 != 0
            || h % 2 != 0
            || w.max(h) > 3840
            || w.min(h) > 2160
            || !(1..=240).contains(&options.fps)
            || options.quantizer > 51
        {
            return Err(AppError::input(
                "invalid video size, frame rate or quantizer",
            ));
        }
        // The crate's RGBA converter uses limited-range BT.601 matrix coefficients.
        let vui = VuiConfig::bt601()
            .color_primaries(ColorPrimaries::Bt709)
            .transfer_characteristics(TransferCharacteristics::Srgb);
        let config = EncoderConfig::new()
            .skip_frames(false)
            .rate_control_mode(RateControlMode::Quality)
            .bitrate(BitRate::from_bps((w * h * options.fps / 8).max(100_000)))
            .qp(QpRange::new(options.quantizer, options.quantizer))
            .complexity(options.complexity)
            .usage_type(UsageType::ScreenContentRealTime)
            .max_frame_rate(FrameRate::from_hz(options.fps as f32))
            .vui(vui);
        let encoder = Encoder::with_api_config(OpenH264API::from_source(), config)
            .map_err(AppError::backend)?;
        let file = File::options()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(AppError::backend)?;
        let muxer = Mp4Writer::write_start(
            BufWriter::new(file),
            &Mp4Config {
                major_brand: (*b"isom").into(),
                minor_version: 512,
                compatible_brands: vec![(*b"isom").into(), (*b"avc1").into()],
                timescale: options.fps,
            },
        )
        .map_err(AppError::backend)?;
        Ok(Self {
            options,
            encoder,
            muxer,
            reader: FrameReadback::default(),
            yuv: YUVBuffer::new(w as usize, h as usize),
            sample: Vec::new(),
            frames: 0,
            failed: false,
        })
    }
    /// Append the canvas's latest committed frame. Repeated captures are permitted.
    /// Blocks under readback/encoding pressure; never advances time or silently drops a frame.
    pub fn capture(&mut self, canvas: &Canvas) -> Result<(), AppError> {
        self.capture_inner::<false>(canvas, VideoCaptureProbe::default())
            .map(|_| ())
    }
    /// Capture one frame with CPU phase timing. GPU execution can overlap render submission.
    #[cfg(feature = "video-diagnostics")]
    pub fn capture_timed(&mut self, canvas: &Canvas) -> Result<VideoCaptureTiming, AppError> {
        self.capture_inner::<true>(canvas, VideoCaptureProbe::default())
    }
    /// Capture with explicit diagnostic probes; timestamp mode requires a profiled render.
    #[cfg(feature = "video-diagnostics")]
    pub fn capture_profiled(
        &mut self,
        canvas: &mut Canvas,
        probe: VideoCaptureProbe,
    ) -> Result<VideoCaptureTiming, AppError> {
        if probe.gpu_timestamps && !canvas.profile_ready {
            return Err(AppError::input("GPU capture requires render_profiled"));
        }
        self.capture_inner::<true>(canvas, probe)
    }
    fn capture_inner<const TIMED: bool>(
        &mut self,
        canvas: &Canvas,
        probe: VideoCaptureProbe,
    ) -> Result<VideoCaptureTiming, AppError> {
        if self.failed {
            return Err(AppError::backend("video writer has failed"));
        }
        if canvas.size != self.options.size || self.frames == u32::MAX {
            return Err(AppError::input(
                "capture requires a rendered canvas of the fixed video size",
            ));
        }
        let mut clock = TIMED.then(Instant::now);
        let (rgba, readback_profile) = if TIMED {
            self.reader
                .read_profiled(&canvas.renderer, probe.spin_wait, probe.gpu_timestamps)
                .map_err(AppError::backend)?
        } else {
            (
                self.reader
                    .read(&canvas.renderer)
                    .map_err(AppError::backend)?,
                ReadbackProfile::default(),
            )
        };
        let readback_wait = lap(&mut clock).saturating_sub(readback_profile.timestamp_read);
        self.failed = true;
        self.yuv.read_rgba8(RgbaSliceU8::new(
            rgba,
            (canvas.size[0] as usize, canvas.size[1] as usize),
        ));
        let conversion = lap(&mut clock);
        let time =
            Timestamp::from_millis(u64::from(self.frames) * 1000 / u64::from(self.options.fps));
        let bits = self
            .encoder
            .encode_at(&self.yuv, time)
            .map_err(AppError::backend)?;
        let encoding = lap(&mut clock);
        let mut sps = Vec::new();
        let mut pps = Vec::new();
        let mut sync = false;
        let mut picture = false;
        self.sample.clear();
        let invalid = || AppError::backend("encoder returned incomplete H.264 output");
        for i in 0..bits.num_layers() {
            let layer = bits.layer(i).ok_or_else(invalid)?;
            for j in 0..layer.nal_count() {
                let raw = layer.nal_unit(j).ok_or_else(invalid)?;
                let nal = raw
                    .strip_prefix(&[0, 0, 0, 1])
                    .or_else(|| raw.strip_prefix(&[0, 0, 1]))
                    .ok_or_else(invalid)?;
                let kind = nal.first().ok_or_else(invalid)? & 31;
                match kind {
                    7 => sps.extend_from_slice(nal),
                    8 => pps.extend_from_slice(nal),
                    _ => {
                        picture |= (1..=5).contains(&kind);
                        sync |= kind == 5;
                        let length = u32::try_from(nal.len()).map_err(AppError::backend)?;
                        self.sample.extend_from_slice(&length.to_be_bytes());
                        self.sample.extend_from_slice(nal);
                    }
                }
            }
        }
        if !picture {
            return Err(invalid());
        }
        if self.frames == 0 {
            if sps.len() < 4 || pps.is_empty() {
                return Err(invalid());
            }
            let mut track = TrackConfig::from(AvcConfig {
                width: canvas.size[0] as u16,
                height: canvas.size[1] as u16,
                seq_param_set: sps,
                pic_param_set: pps,
            });
            track.timescale = self.options.fps;
            self.muxer.add_track(&track).map_err(AppError::backend)?;
        }
        self.muxer
            .write_sample(
                1,
                &Mp4Sample {
                    start_time: u64::from(self.frames),
                    duration: 1,
                    rendering_offset: 0,
                    is_sync: sync,
                    bytes: mp4::Bytes::copy_from_slice(&self.sample),
                },
            )
            .map_err(AppError::backend)?;
        self.frames += 1;
        self.failed = false;
        Ok(VideoCaptureTiming {
            readback_wait,
            readback_profile,
            conversion,
            encoding,
            packetize_write: lap(&mut clock),
        })
    }
    /// Finalize sample tables, flush the file and report success. Empty or failed streams error.
    pub fn finish(mut self) -> Result<VideoSummary, AppError> {
        if self.failed || self.frames == 0 {
            return Err(AppError::backend("cannot finish an empty or failed video"));
        }
        self.muxer.write_end().map_err(AppError::backend)?;
        let file = self
            .muxer
            .into_writer()
            .into_inner()
            .map_err(AppError::backend)?;
        file.sync_all().map_err(AppError::backend)?;
        Ok(VideoSummary {
            frames: self.frames,
            options: self.options,
        })
    }
}
