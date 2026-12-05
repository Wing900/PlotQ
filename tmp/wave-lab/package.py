"""Assemble the local Windows preview package and record real file sizes."""
import json
from pathlib import Path
import shutil
import zipfile

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent.parent
DIST = ROOT / 'dist'
PACKAGE = DIST / 'GX-Waves'
PACKAGE.mkdir(parents=True, exist_ok=True)

# The binary's import table includes VCRUNTIME140.dll. Keep it beside the EXE.
shutil.copy2(Path('C:/Windows/System32/vcruntime140.dll'), PACKAGE / 'vcruntime140.dll')
(PACKAGE / 'README.txt').write_text(
    'PlotQ Waves / Windows x64\n\n'
    '双击 GX-Waves.exe。无需 Rust、Python 或 FFmpeg。需要 Windows 图形驱动。\n'
    '鼠标松开时运动，按住左键时暂停。\n'
    '颜色点选分量；加减号增减分量；sin/cos 切换；ω 滑杆调频率。\n'
    '在上方圆周区域按住拖动，调幅值与相位。下方显示向量与波的叠加。\n'
    '右上下载图标导出 10 秒 MP4，保存到本目录 exports。灰色为处理中，绿色为完成。\n'
    '导出是按当前参数重新绘制，独立于实时窗口，不记录鼠标操作过程。\n\n'
    '这是本机制作的体验包，未在第二台电脑做兼容性验收。\n', encoding='utf-8')
source = (ROOT / 'src/main.rs').read_text(encoding='utf-8')
start = source.index('fn export_video(')
end = source.index('\nfn main()', start)
(PACKAGE / 'video-source.md').write_text(
    '# 本实验实际使用的视频导出代码\n\n'
    'setup 创建场景，paint 更新同一套原语；窗口和导出复用它们。\n'
    'model.time 由 for 循环明确推进，VideoWriter 仅抓拍和封口。\n\n'
    '```rust\n' + source[start:end].strip() + '\n```\n', encoding='utf-8')
registry = REPO / 'output/build-tools/cargo-home/registry/src/index.crates.io-1949cf8c6b5b557f'
notices = PACKAGE / 'notices'
notices.mkdir(exist_ok=True)
shutil.copy2(registry / 'openh264-sys2-0.9.10/upstream/LICENSE', notices / 'OpenH264-LICENSE.txt')
shutil.copy2(registry / 'mp4-0.14.0/LICENSE', notices / 'mp4-LICENSE.txt')
shutil.copy2(REPO / 'src-core/plotq/assets/LICENSE_DEJAVU.txt', notices / 'DejaVu-LICENSE.txt')
(notices / 'README.txt').write_text(
    '本地开发预览，版本追溯见 tmp/wave-lab/Cargo.lock。\n'
    '绘制：plotq / plotq-core；编码：openh264 0.9.10（Rust 封装、BSD-2-Clause）\n'
    '与 OpenH264 C/C++；容器：mp4 0.14.0（MIT）；字体：DejaVu。\n'
    'vcruntime140.dll 为本机 Microsoft C/C++ Runtime，随预览放置于程序目录。\n', encoding='utf-8')
archive = DIST / 'GX-Waves-windows-x64.zip'
with zipfile.ZipFile(archive, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9, strict_timestamps=False) as output:
    for path in sorted(PACKAGE.rglob('*')):
        if path.is_file() and 'exports' not in path.parts:
            output.write(path, path.relative_to(DIST))
full = (PACKAGE / 'GX-Waves.exe').stat().st_size
baseline = DIST / 'GX-Waves-no-video.exe'
sizes = {
    'with_video_exe_bytes': full,
    'without_video_exe_bytes': baseline.stat().st_size,
    'video_increment_bytes': full - baseline.stat().st_size,
    'package_bytes': sum(p.stat().st_size for p in PACKAGE.rglob('*') if p.is_file() and 'exports' not in p.parts),
    'zip_bytes': archive.stat().st_size,
}
(DIST / 'sizes.json').write_text(json.dumps(sizes, indent=2), encoding='utf-8')
print(json.dumps(sizes, indent=2))
