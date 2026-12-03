//! One CPU font/shaping authority for a Figure lifetime and all render targets.
use crate::protocol::value;
use matplotlib_gx_core::text::{
    FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap,
};
use pyo3::prelude::*;
use std::{
    cell::{RefCell, RefMut},
    rc::Rc,
};

pub(crate) type SharedText = Rc<RefCell<TextAuthority>>;
pub(crate) type MetricFont = (String, String, String, u32, u16);

/// One immutable font configuration with its existing shaping cache.
/// Replacing the authority's configuration leaves captured frames on this owner.
#[derive(Clone)]
#[cfg(feature = "render")]
pub(crate) struct TextSnapshot {
    pub generation: u64,
    service: Rc<RefCell<TextService>>,
}
#[cfg(feature = "render")]
impl TextSnapshot {
    pub(crate) fn service_mut(&self) -> PyResult<RefMut<'_, TextService>> {
        self.service
            .try_borrow_mut()
            .map_err(|_| value("Figure text generation already borrowed"))
    }
}

impl crate::figure_session::NativeFigureSession {
    pub(crate) fn text_authority(&self) -> PyResult<SharedText> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        Ok(state.text.clone())
    }
}

pub(crate) fn borrow_text(text: &SharedText) -> PyResult<RefMut<'_, TextAuthority>> {
    text.try_borrow_mut()
        .map_err(|_| value("Figure text service already borrowed"))
}

#[derive(Default)]
pub(crate) struct TextAuthority {
    pub service: Option<Rc<RefCell<TextService>>>,
    pub generation: u64,
    primary: Option<(String, String)>,
    query_faces: Vec<FontFaceRecord>,
}
impl TextAuthority {
    #[cfg(feature = "render")]
    pub(crate) fn snapshot(&self) -> PyResult<TextSnapshot> {
        Ok(TextSnapshot {
            generation: self.generation,
            service: self
                .service
                .as_ref()
                .ok_or_else(|| value("Figure fonts not configured"))?
                .clone(),
        })
    }
    pub(crate) fn measure_text(
        &mut self,
        text: &str,
        size: f64,
        dpi: f64,
    ) -> PyResult<(f64, f64, f64)> {
        let product = self
            .service_mut()?
            .measure(text, style(size, dpi))
            .map_err(value)?;
        let metrics = &product.shaped.metrics;
        let (height, descent) = metrics
            .ink
            .map(|ink| (ink.height(), (-ink.min_y).max(0.)))
            .unwrap_or((0., 0.));
        Ok((metrics.advance_px, height, descent))
    }
    pub(crate) fn configure_primary(&mut self, path: String, sha256: String) -> PyResult<bool> {
        let key = (path.clone(), sha256.clone());
        if self.primary.as_ref() == Some(&key) {
            return Ok(false);
        }
        let mut manifest = FontManifest::new()
            .with_face(FontFaceRecord {
                role: FontRole::Primary,
                family: "DejaVu Sans".into(),
                path: path.into(),
                sha256,
                face_index: 0,
                weight: 400,
                license: "caller-provided licensed font".into(),
                covers_han: false,
            })
            .map_err(value)?;
        for face in &self.query_faces {
            manifest = manifest.with_face(face.clone()).map_err(value)?;
        }
        self.replace(&manifest)?;
        self.primary = Some(key);
        Ok(true)
    }
    pub(crate) fn configure_metrics(&mut self, fonts: Vec<MetricFont>) -> PyResult<bool> {
        let service = self.service_mut()?;
        let primary = service
            .fonts()
            .iter()
            .find(|f| f.role == FontRole::Primary)
            .ok_or_else(|| value("primary font missing"))?
            .clone();
        let mut manifest = FontManifest::new().with_face(primary).map_err(value)?;
        for (family, path, sha256, face_index, weight) in fonts {
            manifest = manifest
                .with_face(FontFaceRecord {
                    role: FontRole::Metrics,
                    family,
                    path: path.into(),
                    sha256,
                    face_index,
                    weight,
                    license: "caller-provided licensed font".into(),
                    covers_han: false,
                })
                .map_err(value)?;
        }
        for face in &self.query_faces {
            if !manifest.faces().contains(face) {
                manifest = manifest.with_face(face.clone()).map_err(value)?;
            }
        }
        if service.fonts() == manifest.faces() {
            return Ok(false);
        }
        drop(service);
        self.replace(&manifest)?;
        Ok(true)
    }
    pub(crate) fn declared_font_height(
        &mut self,
        font: MetricFont,
        size: f64,
        dpi: f64,
    ) -> PyResult<Option<(f64, f64, f64)>> {
        let (family, path, sha256, face_index, weight) = font;
        let face = FontFaceRecord {
            role: FontRole::Metrics,
            family,
            path: path.into(),
            sha256,
            face_index,
            weight,
            license: "caller-provided licensed font".into(),
            covers_han: false,
        };
        let service = self.service_mut()?;
        let position = service.fonts().iter().position(|existing| {
            existing.path == face.path
                && existing.sha256 == face.sha256
                && existing.face_index == face.face_index
        });
        if let Some(position) = position {
            drop(service);
            return Ok(self
                .service_mut()?
                .declared_font_height_metrics(position, style(size, dpi))
                .map_err(value)?
                .map(|font| (font.ascent, font.descent, font.gap)));
        }
        let position = {
            let mut manifest = FontManifest::new();
            for old in service.fonts() {
                manifest = manifest.with_face(old.clone()).map_err(value)?;
            }
            let position = manifest.faces().len();
            manifest = manifest.with_face(face.clone()).map_err(value)?;
            drop(service);
            let add_record = !self.query_faces.contains(&face);
            if add_record {
                self.query_faces.try_reserve(1).map_err(value)?;
            }
            self.replace(&manifest)?;
            if add_record {
                self.query_faces.push(face);
            }
            position
        };
        Ok(self
            .service_mut()?
            .declared_font_height_metrics(position, style(size, dpi))
            .map_err(value)?
            .map(|font| (font.ascent, font.descent, font.gap)))
    }
    fn replace(&mut self, manifest: &FontManifest) -> PyResult<()> {
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| value("font generation exhausted"))?;
        let replacement = TextService::new(manifest, TextLimits::default()).map_err(value)?;
        self.service = Some(Rc::new(RefCell::new(replacement)));
        self.generation = generation;
        Ok(())
    }
    pub(crate) fn service_mut(&self) -> PyResult<RefMut<'_, TextService>> {
        self.service
            .as_ref()
            .ok_or_else(|| value("Figure fonts not configured"))?
            .try_borrow_mut()
            .map_err(|_| value("Figure text generation already borrowed"))
    }
}

pub(crate) fn style(size: f64, dpi: f64) -> TextStyle {
    TextStyle {
        font_size_pt: size,
        dpi,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}
