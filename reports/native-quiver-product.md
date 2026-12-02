# C5 Quiver 产品计算路径接线

日期：2026-12-03。状态：几何 draw 路径切换与定向验收完成；C5/C7 整体仍有剩余项。

## 产品变化

`frontend/artists/quiver.py` 只采集原始 XY/U/V/Umask/current offsets/angles、
小型样式/视图声明及颜色数组。删除 `_init/_make_verts/_h_arrows` 产品调用、
逐箭头 Python Path、NumPy 批量坐标变换及 finite 扫描。视图/几何样式变化复用
Rust-owned source；标准数据 setter 改变来源后才复制新的原始数组。

新增 `fills/render_quiver`，通过现有 FillSession 工厂创建。解码、原生求解、
驻留路径、查询包装分模块管理。RenderPath 提取 `new_owned` 原生入口，Quiver
复用既有 FillScene、LineStore、path flatten/fill/stroke 生命周期。每箭头 fill→stroke
顺序保持；帧提交始终由 Figure composition 统一负责。

几何替换先构建全批候选记录，失败清理新记录，成功后退休旧记录。所有现有
fill/line revision 在更新前预检。颜色/线宽更新复用几何；透明/描边开关变化可
重新建立资源，原生 quiver solve 计数保持不变。关闭释放原生资源与 owner 引用。

首次原生求解结果写回 scale、width、span、变换元数据。后续固定 scale/width
不被数据/视图更新重算。API 查询以不可变 Arc 快照按需创建兼容 Path；绘制过程
不创建 Python Path，也不为 query 预扫描 N 点或分配 N 个 Python 对象槽。

## 查询边界尚待 C7 闭合

目前 `Quiver.get_paths()` 由 `_paths` 返回原生 lazy sequence，支持 len/index/slice/iter
且 Path 对象身份稳定。该容器类型与官方 list 有差异，不能当作最终兼容完成。

新增 `RenderQuiver.query_materialize_paths()` 返回真正 list；同一 geometry revision
重复查询返回同一 list 及同一 Path 对象，已验证。后续固定源码 facade seam 应让
Quiver.get_paths 委托该显式 query。draw 不调用物化接口；禁止为容器兼容恢复逐帧
eager Path/list 构造。

## 实际验证

构建命令：

```powershell
../matplotlib-GX/.venv-gx-build/Scripts/maturin.exe build --release --locked --features render,window --out output/quiver-wheels-acceptance
```

构建环境只有编译工具，缺少 pip/numpy；实际测试使用固定 baseline CPython 3.12.1、
NumPy 2.5.4、Matplotlib 3.11.2，并将原样 wheel 解包到独立 `output/quiver-acceptance-site`，
通过 PYTHONPATH 加载该 wheel 包与 native 二进制。最终测试未替换包内文件。

`tests/python/test_native_quiver_product.py` 的三个检查覆盖：

- 冷帧及数据、样式、范围、DPI、pivot/head 更新时，禁止官方 Quiver 求解与旧
  `_PathsAdapter._sync_geometry` 入口；坐标轴、标签与标题保持启用。
- 视图更新禁止重新采集原始 source；样式更新 solve 次数与 GPU fill geometry bytes
  保持不变；显式 query 的 list/Path 身份、masked local vertices 与切片正确。
- 无效线宽失败保留资源并可恢复；外部 revision 冲突在创建候选资源前拒绝；删除清理。

加上完整 `test_math_engine_product`，最终 wheel **14/14** 通过。日志：
`native-quiver-product-checks/product.log`。

像素对照运行两个独立进程，使用同一最终 native 二进制。参考进程加载冻结于
`tests/fixtures/quiver-reference/adapter.py` 的旧 adapter，通过固定 Matplotlib 求解；
原生进程使用产品 adapter。参考代码只用于诊断，已检查不进入 wheel。
12 个场景 × 冷/数据更新/样式+视图+DPI 更新，共 **36/36 帧逐像素相同**。
所有通道最大差为 0，未设置图像容差。

```powershell
python -m unittest -v test_native_quiver_product test_math_engine_product
python tools/quiver_pixel_reference.py --mode native --output output/quiver-pixels-final/native
python tools/quiver_pixel_reference.py --mode reference --output output/quiver-pixels-final/reference
python tools/quiver_compare_evidence.py output/quiver-pixels-final/native output/quiver-pixels-final/reference reports/native-quiver-product-checks/pixels.json
cargo clippy --locked -p matplotlib-gx-python --features render --lib --no-deps -- -D warnings
```

以上 Python 命令使用 baseline interpreter，并设置 wheel site/tests/python 的 PYTHONPATH。
每帧哈希、二进制、wheel、工作文件哈希及退出码存于
`native-quiver-product-checks/{pixels,manifest}.json`。这是对应构建的历史证据，后续
commit 应在干净检出重新验证。最终 native SHA-256：
`9ba668be45c0a48adccdfd5c04f296f35a93d81be254ac8ce941329e2cc049dc`。

bridge 定向 Clippy `--no-deps -D warnings` 通过；包含 render 依赖时仍有既有 32 条
警告，该全依赖严格检查未通过。定向 rustfmt 和 git diff --check 通过。

## 剩余范围

Quiver 仍调用 ScalarMappable 的颜色求解，待共享原生 normalize/LUT 接管。
范围/aspect/offset-transform 声明仍依赖全局 frontend 当前流程，属于 C3/C7 接线。
标准 get_paths 的 list 容器类型需上述 facade query seam 闭合。尚无整帧性能结论，
此记录不证明 5 ms 或 C5/C7 全部验收通过。
