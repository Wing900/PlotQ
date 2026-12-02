//! Extension of numeric MathText using the same verified primary face.
use super::*;
impl TextService {
    pub(super) fn layout_extended_default(
        &mut self,
        text: &str,
        style: TextStyle,
        family: crate::text::ScientificFamily,
        parameters: crate::text::ScientificParameters,
    ) -> Result<crate::text::ScientificLayout, crate::text::ScientificError> {
        use crate::text::ScientificError;
        if style.weight != 400 || style.italic || style.wrap != TextWrap::None {
            return Err(ScientificError::UnsupportedFont);
        }
        let record = self
            .fonts
            .faces()
            .iter()
            .find(|f| f.role == crate::text::FontRole::Primary)
            .ok_or(ScientificError::UnsupportedFont)?;
        if record.family != "DejaVu Sans" {
            return Err(ScientificError::UnsupportedFont);
        }
        let index = record.face_index;
        let face = self
            .primary_face_cached()
            .ok_or(ScientificError::UnsupportedFont)?;
        let font = self
            .fonts
            .system_mut()
            .get_font(face, Weight(style.weight))
            .ok_or(ScientificError::UnsupportedFont)?;
        crate::text::scientific::layout_extended_default(
            font.data(),
            index,
            text,
            style,
            family,
            parameters,
        )
    }
}
