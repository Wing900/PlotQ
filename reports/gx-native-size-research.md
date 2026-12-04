# GX 原生作品约 1 MB 分发的技术调查

日期：2026-12-04。范围：继续使用 GX 绘制，Windows x64 原生窗口、离线运行，
用户直接打开作品。按完整交付计体积，包含必要的非系统运行库。
本轮仅搜索与源码核对，没有修改构建配置、执行优化构建或启动测试。

## 结论

有明确的体积优化路线，现有证据不足以确认本实验能达到 1 MB。
本次检索没有找到可直接复用、同等功能的 GX/wgpu Windows 1 MB 成品证据。
必须区分原始 EXE、可直接运行的压缩 EXE、需要解压的 ZIP 和完整文件夹体积。

## 本机已有测量与配置

| 项目 | 字节 |
| --- | ---: |
| 实验源码 main.rs | 18,689 |
| 含视频 EXE | 9,848,832 |
| 不含视频 EXE | 9,147,392 |
| 视频功能 EXE 增量 | 701,440 |
| 含视频体验包完整文件 | 9,981,476 |
| 体验包 ZIP | 4,101,190 |
| 默认内嵌 DejaVuSans.ttf 原始资源 | 756,072 |

实验现有 profile 已启用 Thin LTO、codegen-units=1、strip=symbols，不能把这些
当作后续新增收益。当前未显式设置 opt-level=s/z、fat LTO 或 panic=abort。
gx-engine 已关闭 wgpu 默认 features，仅启用 std/dx12/wgsl，其他平台后端已经裁剪。
gx-app 当前强制启用图元、图片和文字功能；字体服务在初始化时创建，默认字体通过
include_bytes 内嵌。是否保留某项图形在场景中，不能代替编译期开关与实际链接分析。

源码出处：`tmp/wave-lab/Cargo.toml`、`src-core/gx-app/Cargo.toml`、
`src-core/gx-app/src/fonts.rs`、`src-core/gx-engine/Cargo.toml`。

## 可执行路线

1. 建立独立的体积 profile，比较 s/z 与现有速度 profile，使用 fat LTO 和
   panic=abort。abort 改变 panic 的终止行为，不取消普通 Result 错误处理。
   各配置的效果依项目而异，z 也可能大于 s；不能预先承诺节省百分比。
   [Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)、
   [rustc opt-level](https://doc.rust-lang.org/rustc/codegen-options/index.html#opt-level)。
2. 按作品选择能力：视频保持可选；将其他确实未用的绘制、文本等能力梳理为合理的
   编译期开关。当前波实验仅有 sin/cos/ω 等固定文字，可以尝试字体子集；动态中文
   作品需要另行保留字形和排版能力。字体文件收益与排版库收益须分开测量。
   [fontTools subset](https://fonttools.readthedocs.io/en/latest/subset/index.html)。
3. 在裁剪后的 EXE 上尝试 UPX，压缩后仍直接运行。官方给出的常见缩减为 50%～70%，
   这是一般说明，不能当作 GX 的实测。Windows 杀毒误报有公开报告，发布兼容性须
   纳入比较。仅用一般压缩比推算当前 9.39 MiB EXE，仍不能得到 1 MiB 的结论。
   [UPX 官方](https://upx.github.io/)、
   [Windows 压缩程序误报实例](https://github.com/upx/upx/issues/856)。
4. 更深层路线是着色器预编译，将工具工作移至构建期。wgpu 30.0.1 已有 DXIL
   passthrough 接口，但官方跟踪项明确指出 passthrough 不等于移除 Naga。
   本地锁定版本的 wgpu-core 仍依赖 Naga，不能保证一个 feature 开关就省掉它。
   passthrough 为 unsafe API，与仓库现有 unsafe_code=forbid 也存在实施边界；
   这项需单独架构评估，当前不建议作为第一步。
   [wgpu 预编译跟踪](https://github.com/gfx-rs/wgpu/issues/9052)、
   [Device API](https://docs.rs/wgpu/30.0.1/wgpu/struct.Device.html#method.create_shader_module_passthrough)。

## 下一步测量顺序

保留当前可运行版本，先按模块分析最终 EXE；然后分别构建大小 profile、字体子集和
能力裁剪版，每一步记录原始 EXE/压缩 EXE/完整交付大小。画面、交互和启动行为
须对齐后才能宣称优化成功；运行验证按用户测试授权执行。
优先稳定构建选项与模块裁剪，再判断是否值得引入压缩或深改着色器管线。
不把共享 DLL、播放器预装或首次联网下载的成本遗漏到统计之外。
