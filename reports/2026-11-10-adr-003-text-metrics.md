# ADR-003：文字度量复用方案（P2 探针）

日期：2026-11-10。状态：**diagnostic run / glyph pipeline NOT_RUN**。执行：ds1017。

## 1. 范围

评估成熟 Rust/原生字体度量接入，锁定字体的少量普通文字与官方 FreeType/Agg 实际度量对照。不实现通用字体引擎、Mathtext 或布局系统。

## 2. 环境与身份

| 项 | 值 |
|---|---|
| 官方度量 | Matplotlib 3.11.2 wheel / Agg；FreeType **2.14.3**；Raqm **0.10.5** |
| Rust 依赖 | `ttf-parser = 0.25.1`，许可证 **MIT OR Apache-2.0**，`https://docs.rs/ttf-parser/0.25.1/` |
| 字体 | 官方 wheel `mpl-data/fonts/ttf/DejaVuSans.ttf`，SHA-256 `3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22` |
| 单位 | 12 point、100 DPI → 16.6667 px/em；TTF units_per_em 用 `size_px / units_per_em` 缩放 |
| rcParam | `text.hinting = "default"`（官方实际值） |

证据：`output/2026-11-10/<HHMMSS>-ds1017-p2-text/{official.json,comparison.json}`；脚本 `experiments/2026-11-10-text-metrics/`。

## 3. 实测宽度（px）

| 文本 | ttf-parser 无 hint 无 kerning | Agg 实际 | Agg−ttf | FreeType no_hinting−ttf | force_autohint−ttf |
|---|---:|---:|---:|---:|---:|
| Hello | 42.2445 | 43.0000 | +0.7555 | −0.0101 | +1.7555 |
| AV | 22.8027 | 22.9375 | +0.1348 | **−1.0527** | −1.8652 |
| The quick | 80.8838 | 82.0000 | +1.1162 | +0.0068 | +0.1162 |
| gyp | 31.0221 | 32.0000 | +0.9779 | −0.0065 | +0.9779 |
| MW | 30.8594 | 32.0000 | +1.1406 | +0.0156 | +0.1406 |

事实：

- 纯 advance 求和与 FreeType `NO_HINTING` 宽度的差在多数样本 ≤0.016 px。
- `AV` 差 −1.05 px：官方 `FT2Font.set_text` 走 Raqm 整形（源码 `src/ft2font.cpp` `set_text → layout`），包含 kerning；ttf-parser 只做 advance 求和，不含整形。
- Agg 使用 `text.hinting="default"`（native hinting）与 Raqm，因此与无 hint 的纯 advance 相差约 +0.13…+1.14 px。
- 仅凭宽度不能证明基线、字形包围盒、hinting 或栅格一致。

## 4. 接入建议与风险

1. 度量：`ttf-parser` 负责字体解析、上下行/advance；整形（kerning、连字、fallback）需 `rustybuzz` 或等价实现；两者均为成熟 MIT/Apache 依赖，但会引入 shaping 差异与额外固定成本。
2. 与官方对齐必须锁定字体文件、字号（point）、DPI 和 hinting 策略；`text.hinting="default"` 意味着 native hinting 参与宽度，纯无 hint 路径不能宣称等价。
3. 字形栅格（若后续需要）是独立层：FreeType hinting/抗锯齿与 Rust 侧 outline 栅格不会逐像素一致，必须用锁定字体、少量普通文字、预声明 ROI 对照。
4. 基线/descent：本轮只记录 hhea/OS/2 与 `get_descent()` 的诊断值，未做布局级验证。
5. 范围外：Mathtext、完整 shaping、字体 fallback、复杂脚本、文字布局与自动换行。

## 5. 未运行

- 未做字形栅格、hinting 等价性、行布局或 Mathtext 对照。
- 未把任何字体依赖加入产品核心；`ttf-parser` 只存在于独立探针 crate。
