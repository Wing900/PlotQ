//! Embed a licensed font: the existing Figure API always needs a text service.
use crate::AppError;
use matplotlib_gx_core::text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService};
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
pub(crate) fn service(manifest: &FontManifest) -> Result<TextService, AppError> {
    if !manifest.is_empty() {
        return TextService::new(manifest, TextLimits::default()).map_err(AppError::backend);
    }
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
    file.write_all(include_bytes!("../assets/DejaVuSans.ttf"))
        .map_err(AppError::backend)?;
    drop(file);
    let manifest = FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: temporary.0.clone(),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
            face_index: 0,
            weight: 400,
            license: "Bitstream Vera / DejaVu; assets/LICENSE_DEJAVU.txt".into(),
            covers_han: false,
        })
        .map_err(AppError::backend)?;
    // The service owns loaded bytes. The temporary file is removed on return.
    TextService::new(&manifest, TextLimits::default()).map_err(AppError::backend)
}
