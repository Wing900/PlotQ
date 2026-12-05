from pathlib import Path
import re

root = Path(__file__).resolve().parents[2]
app = root / 'src-core/plotq'

def edit(name, changes, methods=()):
    path = app / name
    source = path.read_text(encoding='utf-8')
    for old, new in changes:
        if old not in source:
            raise ValueError((name, old))
        source = source.replace(old, new)
    for feature, names in methods:
        for name in names:
            pattern = rf'(?m)^(    )?(pub(?:\(crate\))? fn {name}\b)'
            source, count = re.subn(pattern, lambda m: f'{m[1] or ""}#[cfg(feature = "{feature}")]\n{m[0]}', source)
            if count != 1:
                raise ValueError((name, count))
    path.write_text(source, encoding='utf-8')

cfg_image = '#[cfg(feature = "image")]'
cfg_fill = '#[cfg(feature = "fill")]'
edit('Cargo.toml', [
    ('[features]\n', '[features]\ndefault = ["image", "fill", "bundled-font"]\nimage = ["plotq-core/gpu-image"]\nfill = ["plotq-core/gpu-fill"]\nbundled-font = []\n'),
    ('["gpu-marker", "gpu-fill", "gpu-image", "text"]', '["gpu-marker", "text"]'),
])
edit('src/init.rs', [
    ('use plotq_core::render::primitives::{\n    fill::{FillMesh, FillStyle as NativeFillStyle},\n    image::*,\n    marker::*,\n};', f'{cfg_fill}\nuse plotq_core::render::primitives::fill::{{FillMesh, FillStyle as NativeFillStyle}};\n{cfg_image}\nuse plotq_core::render::primitives::image::*;\nuse plotq_core::render::primitives::marker::*;')
], [('image', ['add_image', 'set_image_extent']), ('fill', ['add_fill'])])
edit('src/context.rs', [
    ('    render::primitives::{\n        fill::{FillMesh, FillStyle as NativeFillStyle},\n        image::*,\n        marker::*,\n    },', '    render::primitives::marker::*,') ,
    ('use std::collections::HashSet;', f'{cfg_fill}\nuse plotq_core::render::primitives::fill::{{FillMesh, FillStyle as NativeFillStyle}};\n{cfg_image}\nuse plotq_core::render::primitives::image::*;\nuse std::collections::HashSet;'),
    ('            Kind::Polygon {', f'            {cfg_fill}\n            Kind::Polygon {{'),
    ('            Kind::Image { .. } =>', f'            {cfg_image}\n            Kind::Image {{ .. }} =>'),
], [('image', ['set_image', 'set_image_pixels', 'set_image_extent', 'premultiply']), ('fill', ['set_fill'])])
edit('src/scene.rs', [
    ('use gx::render::primitives::{\n    fill::{FillHandle, FillScene},\n    image::*,\n    marker::*,\n};', f'{cfg_fill}\nuse gx::render::primitives::fill::{{FillHandle, FillScene}};\n{cfg_image}\nuse gx::render::primitives::image::*;\nuse gx::render::primitives::marker::*;'),
    ('    Polygon {', f'    {cfg_fill}\n    Polygon {{'),
    ('    Image {', f'    {cfg_image}\n    Image {{'),
    ('    pub fills: FillScene,', f'    {cfg_fill}\n    pub fills: FillScene,'),
    ('    pub images: ImageScene,', f'    {cfg_image}\n    pub images: ImageScene,'),
    ('            fills: FillScene::new(),', f'            {cfg_fill}\n            fills: FillScene::new(),'),
    ('            images: ImageScene::new(),', f'            {cfg_image}\n            images: ImageScene::new(),'),
    ('        if let Kind::Image { handle, .. } = node.kind {', f'        {cfg_image}\n        if let Kind::Image {{ handle, .. }} = node.kind {{'),
    ('            Kind::Polygon { handle, .. } => {', f'            {cfg_fill}\n            Kind::Polygon {{ handle, .. }} => {{'),
    ('            Kind::Image { handle, .. } =>', f'            {cfg_image}\n            Kind::Image {{ handle, .. }} =>'),
    ('        let mut fills = Vec::new();', f'        {cfg_fill}\n        let mut fills = Vec::new();'),
    ('        let mut images = Vec::new();', f'        {cfg_image}\n        let mut images = Vec::new();'),
    ('                Kind::Image { handle, extent, .. } => {', f'                {cfg_image}\n                Kind::Image {{ handle, extent, .. }} => {{'),
    ('                fills: Some(FigureFills {', f'                {cfg_fill}\n                fills: Some(FigureFills {{'),
    ('                images: Some(FigureImages {', f'                {cfg_image}\n                images: Some(FigureImages {{'),
], [('image', ['set_image_extent'])])
