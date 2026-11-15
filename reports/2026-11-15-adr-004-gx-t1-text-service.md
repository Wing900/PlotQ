# ADR-004：GX-T1 文字服务选型

- 状态：Proposed（T1 READY_FOR_REVIEW）
- 日期：2026-11-15
- 相关：`docx/20-gx-t-text-and-layout-plan.md`、`reports/2026-11-15-gx-t1-text.md`

## 背景

GX-T 需要一个设备无关的文字测量服务，供轴布局（T2）、glyphon 基线（T3）和 T4 自研文字渲染共用。要求：

1. 同一标签在同一输入下只整形一次。
2. 字体身份可复现，不允许悄悄落到操作系统字体。
3. 墨迹包围盒必须反映实际绘制范围。
4. 默认构建不引入任何新依赖。

## 决策

### D1：整形引擎用 cosmic-text 0.19.0

cosmic-text 0.19.0 是 T3 基线 glyphon 0.12.0 的同一上游，两者共用 wgpu 30.0.1。选它可以让 T3 的 `TextArea` 直接读取 `TextService` 已经整形好的 `cosmic_text::Buffer`，T4 则读同一份 `Arc<ShapedText>`，两条路径都不重复整形。

备选是直接调 harfrust + 自写换行。放弃理由：T3 必须产出 glyphon 能消费的 `Buffer`，自写整形最终仍要构造 cosmic 结构，等于多维护一层。

### D2：自写 `Fallback` 替代 `PlatformFallback`

`cosmic_text::Fallback` 的默认实现 `PlatformFallback` 会回退到操作系统字体列表。GX-T 要求字体身份完全由声明决定，因此实现 `ControlledFallback`，只返回 manifest 声明的家族，并通过 `FontSystem::new_with_locale_and_db_and_fallback` 构造——这是唯一跳过 `load_system_fonts()` 的构造函数。

结果是：即使 fontdb 后续被塞入别的字体，整形器也不会选中它们。测试 `missing_font_file_fails_instead_of_falling_back_to_an_os_font` 锁定了这一行为。

### D3：`swash` 作为直接依赖

`cosmic_text::swash` 是私有模块，只重导出 `SwashContent`、`SwashImage`、`Angle`、`Command`、`Placement`、`Transform`。光栅化需要 `swash::scale::ScaleContext` 与 `swash::scale::Render`，因此必须直接依赖 `swash =0.2.10`。

代价是引入第二套 skrifa/read-fonts（见报告第 6 节）。这组重复只存在于 `text` feature 下，且版本由上游钉死，无法在本仓库消除。

`unicode-script =0.5.9` 同理：`harfrust` 重导出的是它自己的 `Script` 类型，而 `Fallback` trait 签名要求 `unicode_script::Script`。

### D4：形状键排除颜色与位置

`ShapeKey { text: Arc<str>, font_revision, font: FontKey{size_px_bits, weight, italic}, wrap }`。颜色和位置按构造不在键内，因此同一标签在不同颜色、不同坐标下复用同一份整形结果。物理字号以 `pt*dpi/72` 的 `f64` 位模式入键，DPI 只应用一次，DPI 改变自然成为不同的键。

测试 `position_and_color_are_not_part_of_the_shape_key` 与 `dpi_change_invalidates_the_shape` 分别锁定这两条。

### D5：墨迹取自光栅位图而非轮廓包围盒

墨迹包围盒由该字形在**其子像素桶**下实际光栅出的位图计算：`min_y = top - height`、`max_y = top`、`min_x = left`、`max_x = left + width`。轮廓包围盒会忽略子像素定位与 hinting 带来的位移，导致墨迹与实际绘制差半像素。

位图已有缓存，重复查询不重复光栅化。空位图（空格）被过滤，因此空格贡献推进但不贡献墨迹。

### D6：`LINE_HEIGHT_SCALE = 1.2`

`Buffer::new_empty` 在 `line_height == 0` 时 panic，因此行高必须显式给出。取 1.2 倍物理字号与 matplotlib 的默认行距一致，避免 T2 在计算多行文本高度时与 Agg 产生系统性偏差。

### D7：测量与 glyphon 缓冲是两条路径

`measure` 只返回 `Arc<ShapedText>`，命中时是一次哈希查找加一次 `Arc` 克隆。cosmic `Buffer` 由 `glyphon_buffer` 单独构造，每个 `TextArea` 调用一次并持有。

备选是让 `LayoutOutput` 同时携带 `Buffer`，命中时重建。放弃理由：重建 `Buffer` 就是完整整形，命中路径的收益全部消失，实测热采样 2.5–5.7 µs 降不到 0.1 µs。代价是 T3 需要显式调用一次 `glyphon_buffer`，这恰好是 glyphon 的 `TextArea` 生命周期所要的粒度。

`shaping_calls()` 统计整形引擎运行次数，`build_buffer` 是唯一递增点，因此“命中零整形”可被测试和实验直接验证。

## 后果

- 正面：整形结果在 T3 与 T4 之间共享；字体身份可审计；默认构建零新增依赖。
- 负面：`text` feature 下存在三组重复解析 crate；SimHei 只能作为本地夹具；子像素分桶对 bearing 的影响尚未与 Agg 逐例比对。
- 待办：T3 需要集成方提供共享 `Device`/`Queue`；glyphon 的图集入口私有，T4 需要 GX Atlas 适配层；T3 的 `TextArea` 需改为持有 `glyphon_buffer` 的产物。
