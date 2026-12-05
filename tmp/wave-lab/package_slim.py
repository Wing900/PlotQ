from pathlib import Path
import json
import shutil
import zipfile
from inspect_pe import imports

root = Path(__file__).resolve().parents[2]
dist = root / 'tmp/wave-lab/dist'
package = dist / 'PlotQ-Waves-slim'
notices = package / 'notices'
notices.mkdir(exist_ok=True)
shutil.copy2(root / 'src-core/plotq/assets/LICENSE_DEJAVU.txt', notices / 'DejaVu-LICENSE.txt')
shutil.copy2(root / 'src-core/plotq-core/src/render/primitives/stroke/LICENSE-pygfx.txt', notices / 'pygfx-LICENSE.txt')
(package / 'README.txt').write_text(
    'PlotQ Waves / Windows x64 / native DX12\n'
    '双击 PlotQ-Waves.exe。无需安装 Rust、Python 或 FFmpeg。字体与 C Runtime 已内嵌。\n'
    '鼠标松开时运动，按住左键时暂停；拖动向量调幅值与相位。\n'
    '颜色点选择分量，+/- 增减分量，sin/cos 切换，ω 滑杆调频率。\n'
    '此轻量版本无视频导出。仍需 Windows 与兼容的显卡驱动。\n'
    '本轮完成编译和导入表核对，未启动运行测试，尚未进行跨电脑验收。\n', encoding='utf-8')
archive = dist / 'PlotQ-Waves-slim-windows-x64.zip'
with zipfile.ZipFile(archive, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9, strict_timestamps=False) as output:
    for path in sorted(package.rglob('*')):
        if path.is_file():
            output.write(path, path.relative_to(dist))
executable = package / 'PlotQ-Waves.exe'
result = {
    'original_with_video_bytes': (dist / 'GX-Waves/GX-Waves.exe').stat().st_size,
    'original_without_video_bytes': (dist / 'GX-Waves-no-video.exe').stat().st_size,
    'size_profile_without_video_bytes': (dist / 'PlotQ-Waves-size-profile-baseline.exe').stat().st_size,
    'optional_features_subset_font_dynamic_crt_bytes': (dist / 'PlotQ-Waves-slim-dynamic-crt.exe').stat().st_size,
    'standalone_static_crt_exe_bytes': executable.stat().st_size,
    'folder_bytes': sum(p.stat().st_size for p in package.rglob('*') if p.is_file()),
    'zip_bytes': archive.stat().st_size,
    'imports': imports(executable),
}
(dist / 'slim-sizes.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
print(json.dumps(result, indent=2))
