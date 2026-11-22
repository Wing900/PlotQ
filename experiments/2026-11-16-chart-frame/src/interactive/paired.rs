//! Visible, same-Surface comparison using the interactive scene and frame inputs.
use crate::scene;
use matplotlib_gx_core::{
    draw::frame::FrameSlot,
    render::{
        PresentOutcome, SurfaceRenderer,
        primitives::{stroke::LineRenderRequest, text::TextBatchRequest},
    },
    text::TextService,
};
use std::{
    fs::File,
    io::{BufWriter, Write},
    time::Instant,
};

const WARM: usize = 120;
const SAMPLES: usize = 300;
const ARMS: usize = 6;

pub(super) struct Run {
    arm: usize,
    aa: bool,
    flip: bool,
    frame: usize,
    size: Option<(u32, u32, usize)>,
    reference: Option<Vec<u8>>,
    csv: BufWriter<File>,
    output: std::path::PathBuf,
}

impl Run {
    pub(super) fn from_env() -> scene::Result<Option<Self>> {
        let Some(path) = std::env::var_os("GX_CHART_PAIRED_CSV") else {
            return Ok(None);
        };
        let output = std::path::PathBuf::from(path);
        let mut csv = BufWriter::new(File::create(&output)?);
        writeln!(
            csv,
            "round,route,sample,cpu_ns,labels,width,height,acquire_ns,text_ns,stroke_prepare_ns,other_encode_ns,submit_ns,present_ns,other_ns"
        )?;
        Ok(Some(Self {
            arm: 0,
            aa: std::env::var_os("GX_CHART_PAIRED_AA").is_some(),
            flip: std::env::var_os("GX_CHART_PAIRED_FLIP").is_some(),
            frame: 0,
            size: None,
            reference: None,
            csv,
            output,
        }))
    }

    pub(super) fn done(&self) -> bool {
        self.arm == ARMS
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut SurfaceRenderer<'_>,
        lines: &[LineRenderRequest<'_>],
        slots: &[FrameSlot],
        request: TextBatchRequest,
        service: &mut TextService,
    ) -> scene::Result<()> {
        let round = self.arm / 2;
        let first_backend = (self.arm % 2 == round % 2) != self.flip;
        let auto = first_backend && !self.aa;
        let route = if auto {
            "resident"
        } else if first_backend {
            "t3-a"
        } else {
            "t3"
        };
        let capture = self.frame == WARM + SAMPLES;
        let labels = request.labels.len();
        let size = renderer.window_size();
        let inputs = (size.0, size.1, labels);
        if *self.size.get_or_insert(inputs) != inputs {
            return Err("window size or label count changed during paired measurement".into());
        }
        if capture {
            renderer.request_snapshot_for_acceptance();
        }
        let start = Instant::now();
        let mut external_text = std::time::Duration::ZERO;
        let (outcome, _) = if auto {
            renderer.draw_frame_depth_with_text_request(lines, &[], slots, request, service)?
        } else {
            let batch = renderer.prepare_depth_text_batch(service, request)?;
            external_text = start.elapsed();
            renderer.draw_frame_depth_with_text_batch(lines, &[], slots, batch)?
        };
        let elapsed = start.elapsed();
        if outcome != PresentOutcome::Submitted {
            return Err(format!("{route} frame did not submit: {outcome:?}").into());
        }
        if renderer
            .last_resident_receipt()
            .is_some_and(|r| r.published)
            != auto
        {
            return Err(format!(
                "unexpected text publication: expected {route}, round {round}, frame {}",
                self.frame
            )
            .into());
        }
        if capture {
            let image = renderer
                .take_snapshot_for_acceptance()
                .ok_or("missing snapshot")?;
            let file = File::create(
                self.output
                    .with_extension(format!("round-{round}-{route}.png")),
            )?;
            let mut encoder = png::Encoder::new(BufWriter::new(file), image.width, image.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header()?.write_image_data(&image.rgba)?;
            if let Some(reference) = self.reference.take() {
                let different = reference
                    .chunks_exact(4)
                    .zip(image.rgba.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                eprintln!(
                    "round={round} labels={labels} size={}x{} differing_pixels={different}",
                    size.0, size.1
                );
                if different != 0 {
                    return Err("chart cross-route pixel parity failed".into());
                }
            } else {
                self.reference = Some(image.rgba);
            }
            self.csv.flush()?;
            self.frame = 0;
            self.arm += 1;
        } else {
            if self.frame >= WARM {
                let t = renderer
                    .last_ordered_timing()
                    .ok_or("missing stage timing")?;
                let other = elapsed.saturating_sub(
                    external_text + t.acquire + t.prepare + t.encode + t.submit + t.present,
                );
                writeln!(
                    self.csv,
                    "{round},{route},{},{},{labels},{},{},{},{},{},{},{},{},{}",
                    self.frame - WARM,
                    elapsed.as_nanos(),
                    size.0,
                    size.1,
                    t.acquire.as_nanos(),
                    (external_text + t.text).as_nanos(),
                    t.prepare.as_nanos(),
                    t.encode.saturating_sub(t.text).as_nanos(),
                    t.submit.as_nanos(),
                    t.present.as_nanos(),
                    other.as_nanos(),
                )?;
            }
            self.frame += 1;
        }
        Ok(())
    }
}
