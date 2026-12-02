//! Pinned font-role/codepoint selection, independent of metrics or font loading.
use super::ScientificFamily;
use super::syntax::FontRole;
mod tables {
    include!("font_tables.rs");
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selection {
    pub role: &'static str,
    pub codepoint: u32,
    pub slanted: bool,
}
fn contains(ranges: &[(u32, u32)], code: u32) -> bool {
    let index = ranges.partition_point(|&(_, last)| last < code);
    ranges
        .get(index)
        .is_some_and(|&(first, last)| first <= code && code <= last)
}
fn role_name(role: FontRole) -> &'static str {
    match role {
        FontRole::Default => "primary",
        FontRole::Normal => "normal",
        FontRole::Roman => "rm",
        FontRole::Italic => "it",
        FontRole::Bold => "bf",
    }
}

pub(crate) fn select(
    family: ScientificFamily,
    role: FontRole,
    character: char,
    command: Option<&str>,
) -> Selection {
    let mut name = role_name(role);
    let mut code = character as u32;
    if role == FontRole::Default {
        return Selection {
            role: "primary",
            codepoint: code,
            slanted: false,
        };
    }
    if family == ScientificFamily::ComputerModern {
        let mut encoded = [0u8; 4];
        let symbol = character.encode_utf8(&mut encoded);
        let selected = tables::CM_SYMBOLS.iter().find(|(key, _, _)| match command {
            Some(command) => key.strip_prefix('\\') == Some(command),
            None => *key == symbol,
        });
        if let Some(&(_, face, code)) = selected {
            return Selection {
                role: face,
                codepoint: code,
                slanted: matches!(face, "cmmi10" | "cmti10"),
            };
        }
        if role == FontRole::Normal && character.is_ascii_digit() {
            name = "rm";
        }
        let face = match name {
            "rm" => "cmr10",
            "it" => "cmti10",
            "normal" => "cmmi10",
            "bf" => "cmb10",
            _ => "cmr10",
        };
        return Selection {
            role: face,
            codepoint: code,
            slanted: matches!(name, "it" | "normal"),
        };
    }
    if family == ScientificFamily::StixSans {
        let class = role_name(role);
        if let Some(&(_, start, _, font, offset)) =
            tables::STIX_SANS
                .iter()
                .find(|&&(class_name, start, end, _, _)| {
                    class_name == class && start <= code && code <= end
                })
        {
            code = code - start + offset;
            name = font;
        }
    }
    if matches!(family, ScientificFamily::Stix | ScientificFamily::StixSans) {
        if matches!(name, "rm" | "it" | "normal")
            && let Some(&(_, fixed)) = tables::STIX_FIXES
                .iter()
                .find(|&&(source, _)| source == code)
        {
            code = fixed;
        }
        if (0xe000..=0xf8ff).contains(&code) {
            name = match name {
                "rm" => "nonunirm",
                "it" => "nonuniit",
                "bf" => "nonunibf",
                other => other,
            };
        }
    }
    if name == "normal" && code < 0x10000 {
        name = if contains(tables::LETTERS, code) && !contains(tables::GREEK_CAPITALS, code) {
            "it"
        } else {
            "rm"
        };
    }
    Selection {
        role: name,
        codepoint: code,
        slanted: name == "it",
    }
}
