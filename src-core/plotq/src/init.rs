use crate::{
    scene::{Kind, make_line, marker_color, validate_points},
    types::*,
};
#[cfg(feature = "fill")]
use plotq_core::render::primitives::fill::{FillMesh, FillStyle as NativeFillStyle};
#[cfg(feature = "image")]
use plotq_core::render::primitives::image::*;
use plotq_core::render::primitives::marker::*;

/// Setup-only object creation. FrameCtx cannot construct or obtain this context.
pub type InitCtx<'a> = crate::context::Context<'a, ()>;

impl InitCtx<'_> {
    /// Create a line with initial data. Metadata defaults to World, z=0 and no clip.
    pub fn add_line(
        &mut self,
        points: impl AsRef<[[f64; 2]]>,
        style: LineStyle,
    ) -> Result<LineId, AppError> {
        let points = points.as_ref();
        validate_points(points)?;
        self.insert_line(
            plotq_core::model::LineData::from_points(points.to_vec()),
            style,
        )
    }
    /// Own Y samples at origin + i * step. The line keeps its X axis on Y exchanges.
    pub fn add_sampled_line(
        &mut self,
        origin: f64,
        step: f64,
        y: Vec<f64>,
        style: LineStyle,
    ) -> Result<LineId, AppError> {
        let data =
            plotq_core::model::LineData::sampled(origin, step, y).map_err(AppError::input)?;
        self.insert_line(data, style)
    }
    fn insert_line(
        &mut self,
        data: plotq_core::model::LineData,
        style: LineStyle,
    ) -> Result<LineId, AppError> {
        crate::context::nonnegative(style.width)?;
        style.appearance.validate().map_err(AppError::backend)?;
        let model = make_line(self.scene.next_index(), data, style)?;
        self.scene
            .push(Kind::Line {
                model,
                style,
                preview: None,
                local: None,
            })
            .map(LineId)
    }
    /// Create circular scatter with a fixed logical-pixel diameter.
    pub fn add_scatter(
        &mut self,
        points: impl AsRef<[[f64; 2]]>,
        style: ScatterStyle,
    ) -> Result<ScatterId, AppError> {
        let points = points.as_ref();
        validate_points(points)?;
        let handle = self
            .scene
            .markers
            .insert(
                points.to_vec(),
                style.geometry(1.)?,
                MarkerStyle::filled(marker_color(style.color)),
            )
            .map_err(AppError::backend)?;
        self.scene
            .push(Kind::Scatter {
                handle,
                style,
                count: points.len(),
            })
            .map(ScatterId)
    }
    /// Create a filled simple polygon. This call validates and triangulates its exterior.
    #[cfg(feature = "fill")]
    pub fn add_fill(
        &mut self,
        exterior: impl AsRef<[[f64; 2]]>,
        style: FillStyle,
    ) -> Result<FillId, AppError> {
        let mesh = FillMesh::polygon(exterior.as_ref()).map_err(AppError::backend)?;
        let handle = self
            .scene
            .fills
            .insert(
                mesh,
                NativeFillStyle {
                    color: style.color.0,
                    clip: None,
                },
            )
            .map_err(AppError::backend)?;
        self.scene
            .push(Kind::Polygon {
                handle,
                color: style.color,
            })
            .map(FillId)
    }
    /// Create single-line text at the left end of its baseline, initially in World space.
    pub fn add_text(
        &mut self,
        content: &str,
        position: [f64; 2],
        style: TextStyle,
    ) -> Result<TextId, AppError> {
        validate_points(&[position])?;
        crate::context::validate_text(content)?;
        style.validate_size()?;
        let slot = self.scene.text_count;
        let next = slot
            .checked_add(1)
            .ok_or_else(|| AppError::input("too many text objects"))?;
        let id = self
            .scene
            .push(Kind::Text {
                slot,
                position,
                style,
                content: content.into(),
                shaped: None,
            })
            .map(TextId)?;
        self.scene.text_count = next;
        Ok(id)
    }
    /// Create a straight RGBA8 image, with row zero at the top. Initial extent is [0,width,0,height].
    #[cfg(feature = "image")]
    pub fn add_image(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<ImageId, AppError> {
        let length = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .filter(|v| *v > 0 && *v <= 256 * 1024 * 1024)
            .ok_or_else(|| AppError::input("invalid image dimensions or image exceeds 256 MiB"))?;
        if pixels.len() != length {
            return Err(AppError::input("image byte length mismatch"));
        }
        let lut = LutSpec::from_packed(2, vec![0; 20])
            .ok_or_else(|| AppError::input("invalid internal image LUT"))?;
        let handle = self
            .scene
            .images
            .insert(
                (height, width),
                ImageData::Rgba8(crate::context::premultiply(pixels)),
                ImageStyle {
                    vmin: 0.,
                    vmax: 1.,
                    clip: false,
                    interp: InterpMode::Nearest,
                    origin: Origin::Upper,
                    lut,
                },
            )
            .map_err(AppError::backend)?;
        self.scene
            .push(Kind::Image {
                handle,
                width,
                height,
                extent: [0., f64::from(width), 0., f64::from(height)],
            })
            .map(ImageId)
    }
}
