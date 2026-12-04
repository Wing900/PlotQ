//! Explicit font sources share the existing verification and shaping service.
use crate::AppError;
use plotq_core::text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService};
use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct TemporaryFont(PathBuf);
impl Drop for TemporaryFont {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
/// A program-owned regular-weight TTF, optionally subset for this work.
#[derive(Clone, Copy)]
pub struct EmbeddedFont {
    /// Family name stored in the font's own name table.
    pub family: &'static str,
    /// Complete TTF bytes; use include_bytes! to package them in the executable.
    pub bytes: &'static [u8],
    /// Lowercase hexadecimal SHA-256, verified before the font is loaded.
    pub sha256: &'static str,
    /// License identifier; distribute the corresponding license with the work.
    pub license: &'static str,
}
pub(crate) enum FontSource {
    Default,
    Manifest(FontManifest),
    Embedded(EmbeddedFont),
}
pub(crate) fn service(source: &FontSource) -> Result<TextService, AppError> {
    let font = match source {
        FontSource::Manifest(manifest) if !manifest.is_empty() => {
            return TextService::new(manifest, TextLimits::default()).map_err(AppError::backend);
        }
        FontSource::Embedded(font) => *font,
        FontSource::Default | FontSource::Manifest(_) => bundled()?,
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (temporary, mut file) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("gx-app-font-{}-{id}.ttf", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => break (TemporaryFont(path), file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(AppError::backend(e)),
        }
    };
    file.write_all(font.bytes).map_err(AppError::backend)?;
    drop(file);
    let manifest = FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: font.family.into(),
            path: temporary.0.clone(),
            sha256: font.sha256.into(),
            face_index: 0,
            weight: 400,
            license: font.license.into(),
            covers_han: false,
        })
        .map_err(AppError::backend)?;
    // The service owns loaded bytes. The temporary file is removed on return.
    TextService::new(&manifest, TextLimits::default()).map_err(AppError::backend)
}

fn bundled() -> Result<EmbeddedFont, AppError> {
    #[cfg(feature = "bundled-font")]
    {
        Ok(EmbeddedFont {
            family: "DejaVu Sans",
            bytes: include_bytes!("../assets/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22",
            license: "Bitstream Vera / DejaVu; assets/LICENSE_DEJAVU.txt",
        })
    }
    #[cfg(not(feature = "bundled-font"))]
    {
        Err(AppError::input(
            "font source required: use App::font or App::fonts",
        ))
    }
}
