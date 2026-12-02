# Public Text layout and native wrapping increment

2026-12-03。静态 `Text._get_layout` 已切换到原生 multiline composition。renderer 保留现有 measurement callback、hinting 和自定义后端契约；GX 的回调仍使用同 Figure TextService。没有为 GX 添加 Python MathText fallback。

`text_layout_options` 是 shaped-layout 与 measured-layout 共用的参数解析入口。纯核支持任意有限角度，并实现 xtick/ytick 的角度边界 alignment。font-height 优先 renderer hook；无 hook 时把 FontManager 解析的 face 身份声明给已有 TextAuthority，读取同 ResolvedFonts 的 OS/2/hhea。缺失表时由 renderer 测量 `lp`，差值计算仍由 Rust 完成。附加 query faces 排在 scientific face 声明之后；重配 scientific manifest 保留它们，quad 索引不漂移。

验证：

- unchanged Matplotlib 3.11.2 + Agg renderer 生成独立结果，1440 场景覆盖四种字体、六种角度、三种水平与五种垂直对齐、四种 rotation mode，并交错多行、数学文本和 line spacing。
- 实际重建的静态 Matplotlib wheel 上，通过标准 `Text._get_layout` 再跑同 1440 场景，全通过。
- 六帧完整标准 Agg draw 与独立官方图像逐字节相同。该验证同时发现并修复默认 XAxis 尚无 `_tick_position` 的边界：家具 provider 使用官方的 bottom 默认值。
- CPU 字体资源验证覆盖额外 metrics face 的追加，以及 scientific manifest 重声明后 glyph 输出与 quad 索引保持一致。

对应工具为 `public_text_layout_check.py`、`public_text_draw_check.py`、`cpu_text_authority_check.py`。报告 `native-public-text-layout-static.json`、`native-public-text-draw-static.json` 与 `native-public-text-facade-build.json` 记录独立 oracle / binary / 静态 source 构建身份。测试环境原样解包两份 wheel，最终像素证据没有 provider overlay。

自动换行原生模块与 CPU callback bridge 已通过 42 组词分割/候选测量顺序对照及 42 组边界几何对照，包含空词、显式换行、NaN/Inf 可用宽度、原异常对象传递和 callback 内 reentrant close。PyO3 receiver 与 Figure borrow 在调用用户测量前均释放。recipe 已启用为 `text_wrap.json`，实际重建 Matplotlib 3.11.2+gx.6 wheel 后通过标准 Text 方法对照独立官方冻结 oracle，同 84 组与 callback 契约全部通过。构建 SHA 与 oracle 身份见 `native-public-text-wrap-static.json`。

剩余：GX arbitrary-angle scientific glyph 绘制、Logit/Eng 新数学产物、typed tick 完整 static cutover、FigureInputs Font-domain 产品失效接线与其余 C7 热路径。
