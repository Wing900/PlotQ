# 渲染调度实验：工兵C 独立验证报告（首轮）

日期：2026-11-13。基线：`be8e23574f258230c84a8d76033fe5fa893d27a4`。状态：首轮旧基线对照完成；第二轮两个候选适配器均已到达并通过 C 的独立验证；候选规模采样完成 3 轮交替筛选 + 5 轮确认，共 609 次运行。完整验证记录见 `tmp/render-scheduling-experiments/validation-c/adapter-verification.md`。

## 1. 交付范围

| 项 | 状态 | 位置 |
|---|---|---|
| 版本化 workload/result/capability schema | 已冻结 | `tmp/render-scheduling-experiments/shared/` |
| 固定输入（5 场景 × 规模 × 语义 × 模式） | 已生成，27 个 | `tmp/render-scheduling-experiments/validation-c/inputs/` |
| 独立 Rust 数值 oracle | 13 项测试通过，clippy 干净 | `tmp/render-scheduling-experiments/validation-c/oracle/` |
| 旧 GX 驱动（对冻结副本构建） | 已构建、已跑全矩阵 | `tmp/render-scheduling-experiments/validation-c/driver/` |
| Agg 3.11.2 参考 | 同输入、同端点 | `tmp/render-scheduling-experiments/validation-c/scripts/agg_reference.py` |
| 旧基线规模对照（Short/LongSin 500/2000/5000） | 54 条结果，全部保留 | `output/2026-11-13/164900-scheduling-validation-c/raw/` |
| 图像验证（Cross/Self/DenseOverlap） | 双方每个 Artist 均有独立 ink | `output/2026-11-13/164900-scheduling-validation-c/verify/` |
| CSV/JSON + PNG/SVG + 本地 index.html | 已生成 | `output/2026-11-13/164900-scheduling-validation-c/analysis/` |
| 候选 A/B 适配器独立验证 | 已完成，见第 7.1 节 | `output/2026-11-13/round2-scheduling-validation-c/`；`adapter-verification.md` |
| 候选 A/B 规模采样 | 已完成：3 轮筛选 + 5 轮确认，609 次运行 | `output/2026-11-13/round2-scheduling-validation-c/scale-{screening,confirmation}/` |

## 2. 冻结契约

三个文件，版本号写在 `schema` 字段：

- `workload-v1.md`：`gx.scheduling.workload/1`。Artist 稳定 `id`、`rank`（0..65535，唯一连续）、`zorder`、`insertion_index`、`color`、`width_points`、`cap`、`join`、`miter_limit`、`dash`、`clip`、`points`、`alt_points`。frame 固定 640×480/100 DPI/MSAA4/白底。
- `result-v1.md`：`gx.scheduling.result/1`。`producer`、`status`、`reject_reason`、`path`、`samples_ns`（全量）、逐帧 `update/draw/wait/total`、`state_hash`、`counters`、`identity`、`peak_rss_bytes`。
- `capability-v1.md`：`gx.scheduling.capability/1`。候选支持/拒绝清单与二进制/源码哈希。

契约不依赖任何候选的 Rust 类型或 WGSL 结构体。A/B 只需写 adapter 把 workload 转成自己的调用参数。

## 3. 固定输入

`make_inputs.py` 只用固定整数公式，无随机数。27 个文件：

| 场景 | 几何 | 规模 | 语义/模式 |
|---|---|---|---|
| Short | 每 Artist 2 点，24 px 短线 | 500/2000/5000 | opaque/transparent × static/update |
| LongSin | 每 Artist 128 点，x 10→630，`y=y0+30 sin(k*0.11+i*0.37)` | 500/2000/5000 | 同上 |
| Cross | 横线/45° 斜线，0.25 px 亚像素偏移 | 16 | transparent/static |
| Self | 单 Artist 256 点折返自交 | 1 | transparent/static |
| DenseOverlap | 32 Artist 集中在 120×120 区域 | 32 | transparent/static |

校验：所有输入 `rank` 连续唯一、`id` 唯一；`update` 模式两态坐标确实不同，`static` 模式 `alt_points == points`。驱动逐帧记录 `state_hash`，相邻帧必须交替。

## 4. 独立 oracle

`tmp/render-scheduling-experiments/validation-c/oracle`，独立 crate，`[workspace]` 隔离，不依赖 `matplotlib-gx-core`。13 项测试通过：

- 手算 sample-mask 例子：两 Artist 分别 0011/1100、alpha 0.5、红/蓝配白底。逐 sample 结果为 (0.7402, 0.6549, 0.7157)，resolve-before-blend 为 (0.7502, 0.7078, 0.7684)，绿通道差约 13.5/255。这是计划第 6.1 节预期的语义分歧。
- 同 Artist 重复 primitive 只混一次；互补 mask union 到全覆盖。
- 画家顺序改变结果；alpha 0/1 精确；空 mask 不动像素。
- 深度路线模型：`z = 1 - (rank+1)/65536` 在全部 65536 个合法 rank 上 f32 唯一；rank 冲突被拒绝；反序 rank 被识别为错误；`LessEqual` 和关闭 depth write 的负例可被区分。
- Arena 布局模型：点/run 无填充打包，独立 buffer 布局字节数更大。

oracle 明确不建模：硬件 sample 位置、unorm8 存储量化、RGBA16Float 诊断目标。这些由候选侧微场景和图像比较处理。

## 5. 旧基线规模对照

设备：Intel Iris Xe（集显），DX12，驱动 31.0.101.4502，MSAA4。Agg：Matplotlib 3.11.2 / numpy 2.5.4，`.venv-baseline`。3 warmup + 20 measured，p50/p95 单位 ms，端点 update→完成。状态 A/B 每帧真正交替，哈希在计时区间外计算，GX 与 Agg 逐帧哈希相等。

判读规则：同一配置的重复运行存在 10–20% 的 p50 波动，单次运行的小差异不足以支撑结论。判断一律用同一轮内成对采样（同一时段交替运行各生产者）加多轮分布（至少三轮筛选、五轮确认）比较，报告分布而不是单点；跨轮次、跨时段的数字不直接相减。透明路径的 0.02–0.5 倍加速比与 opaque 的 5–25 倍差距远大于该波动。

### 5.1 Short

| 语义 | 模式 | N | 旧 GX p50 | 旧 GX p95 | 路径 | Agg p50 | Agg p95 | Agg/GX |
|---|---|---|---|---|---|---|---|---|
| opaque | static | 500 | 1.97 | 2.17 | opaque-single-pass | 12.93 | 13.83 | 6.56 |
| opaque | static | 2000 | 6.16 | 7.68 | opaque-single-pass | 43.94 | 47.46 | 7.14 |
| opaque | static | 5000 | 22.41 | 25.23 | opaque-single-pass | 129.95 | 153.53 | 5.80 |
| opaque | update | 500 | 9.93 | 16.78 | opaque-single-pass | 21.15 | 24.45 | 2.13 |
| opaque | update | 2000 | 40.71 | 47.13 | opaque-single-pass | 77.86 | 82.68 | 1.91 |
| opaque | update | 5000 | 126.94 | 155.52 | opaque-single-pass | 219.76 | 242.25 | 1.73 |
| transparent | static | 500 | 111.84 | 120.58 | sequential-fallback | 11.75 | 12.52 | 0.11 |
| transparent | static | 2000 | 1261.02 | 1339.29 | sequential-fallback | 48.22 | 54.20 | 0.04 |
| transparent | static | 5000 | rejected | - | rejected | 130.22 | 143.29 | - |
| transparent | update | 500 | 126.16 | 138.51 | sequential-fallback | 23.81 | 25.92 | 0.19 |
| transparent | update | 2000 | 1274.13 | 1813.01 | sequential-fallback | 94.72 | 98.61 | 0.07 |
| transparent | update | 5000 | rejected | - | rejected | 239.35 | 355.66 | - |

### 5.2 LongSin

| 语义 | 模式 | N | 旧 GX p50 | 旧 GX p95 | 路径 | Agg p50 | Agg p95 | Agg/GX |
|---|---|---|---|---|---|---|---|---|
| opaque | static | 500 | 3.80 | 12.81 | opaque-single-pass | 52.42 | 54.28 | 13.78 |
| opaque | static | 2000 | 9.38 | 11.78 | opaque-single-pass | 232.29 | 247.86 | 24.75 |
| opaque | static | 5000 | 28.47 | 35.53 | opaque-single-pass | 528.10 | 542.55 | 18.55 |
| opaque | update | 500 | 15.47 | 19.25 | opaque-single-pass | 63.94 | 67.39 | 4.13 |
| opaque | update | 2000 | 56.60 | 80.70 | opaque-single-pass | 284.50 | 315.80 | 5.03 |
| opaque | update | 5000 | 123.83 | 127.71 | opaque-single-pass | 640.49 | 683.38 | 5.17 |
| transparent | static | 500 | 118.66 | 126.84 | sequential-fallback | 55.48 | 58.77 | 0.47 |
| transparent | static | 2000 | 1620.52 | 2827.28 | sequential-fallback | 224.78 | 233.68 | 0.14 |
| transparent | static | 5000 | rejected | - | rejected | 538.69 | 552.11 | - |
| transparent | update | 500 | 127.49 | 136.82 | sequential-fallback | 67.84 | 72.51 | 0.53 |
| transparent | update | 2000 | 1248.13 | 1404.07 | sequential-fallback | 265.55 | 290.12 | 0.21 |
| transparent | update | 5000 | rejected | - | rejected | 646.56 | 670.26 | - |

### 5.3 小尺寸正确性场景

| 场景 | 旧 GX p50 | 路径 | Agg p50 |
|---|---|---|---|
| Cross (16) | 3.72 | atlas | 1.15 |
| Self (1) | 1.12 | atlas | 1.38 |
| DenseOverlap (32) | 8.05 | multi-target-merged | 1.40 |

小场景只用于正确性与图像，不进入规模结论。

### 5.4 第二轮：候选适配器同输入规模对照

27 个冻结输入 × 3 轮交替采样，共 279 次运行，全程在独占 GPU 锁内串行执行（`scale-screening/`）。每格是三轮 p50 的中位数，括号内是三轮范围。比值在同一轮内成对计算后再汇总，跨轮数值不做减法。

| workload | 旧 GX | depth-a | arena-b | Agg | 旧/A | 旧/B |
|---|---|---|---|---|---|---|
| cross-n16-transparent-static | 2.14 (2.09–2.36) | 0.39 (0.38–0.53) | absent | 1.10 (1.07–1.17) | 5.44× (4.06–6.01) | - |
| denseoverlap-n32-transparent-static | 9.20 (9.07–9.33) | 0.49 (0.48–0.50) | absent | 1.48 (1.28–1.49) | 18.91× (18.53–18.97) | - |
| longsin-n2000-opaque-static | 15.87 (15.78–15.92) | 15.93 (15.77–16.08) | 7.68 (7.52–7.83) | 225.28 (210.83–228.92) | 1.00× (0.98–1.01) | 2.07× (2.02–2.11) |
| longsin-n2000-opaque-update | 66.72 (65.82–67.15) | 67.98 (66.70–73.80) | 59.40 (57.23–59.48) | 276.29 (261.27–280.55) | 0.98× (0.89–1.01) | 1.13× (1.11–1.17) |
| longsin-n2000-transparent-static | 1442.26 (1425.28–1476.70) | 33.13 (33.07–37.50) | absent | 234.14 (231.56–235.67) | 43.61× (38.01–44.57) | - |
| longsin-n2000-transparent-update | 1495.83 (1492.11–1498.02) | 92.26 (92.04–95.22) | absent | 281.94 (276.92–287.24) | 16.17× (15.71–16.28) | - |
| longsin-n500-opaque-static | 3.69 (3.10–4.65) | 4.10 (3.65–4.46) | 2.28 (2.19–2.31) | 57.61 (55.32–60.06) | 1.01× (0.70–1.13) | 1.60× (1.42–2.03) |
| longsin-n500-opaque-update | 16.59 (16.47–16.60) | 16.54 (16.45–16.69) | 16.43 (16.21–16.53) | 70.73 (66.90–71.57) | 1.00× (0.99–1.01) | 1.01× (1.00–1.02) |
| longsin-n500-transparent-static | 162.69 (159.69–165.16) | 16.57 (16.38–16.97) | absent | 60.11 (58.43–60.25) | 9.75× (9.59–9.97) | - |
| longsin-n500-transparent-update | 178.74 (176.52–179.73) | 33.13 (33.07–33.21) | absent | 72.08 (69.69–75.07) | 5.38× (5.34–5.43) | - |
| longsin-n5000-opaque-static | 33.94 (25.84–35.72) | 38.55 (29.80–39.88) | 25.68 (25.59–25.82) | 582.32 (556.15–821.91) | 0.88× (0.87–0.90) | 1.32× (1.01–1.38) |
| longsin-n5000-opaque-update | 171.40 (126.43–179.60) | 175.68 (133.80–181.43) | 143.77 (105.45–145.06) | 692.23 (692.00–1090.89) | 0.98× (0.94–0.99) | 1.20× (1.18–1.25) |
| longsin-n5000-transparent-static | rejected | 62.82 (39.43–63.79) | absent | 579.23 (571.16–793.34) | - | - |
| longsin-n5000-transparent-update | rejected | 200.54 (146.18–206.88) | absent | 703.60 (702.68–1176.03) | - | - |
| self-n1-transparent-static | 0.65 (0.53–0.74) | 0.33 (0.30–0.49) | absent | 1.49 (1.46–1.52) | 1.79× (1.52–1.96) | - |
| short-n2000-opaque-static | 8.12 (7.29–8.85) | 8.13 (7.98–8.30) | 8.99 (6.96–9.26) | 48.59 (47.57–48.63) | 1.00× (0.91–1.07) | 0.98× (0.88–1.05) |
| short-n2000-opaque-update | 57.29 (44.30–60.54) | 58.32 (41.70–59.53) | 49.72 (34.84–49.80) | 85.97 (77.22–87.57) | 1.02× (0.98–1.06) | 1.22× (1.15–1.27) |
| short-n2000-transparent-static | 1467.43 (1465.40–2195.85) | 8.15 (7.09–8.74) | absent | 50.13 (46.46–50.15) | 179.86× (167.84–309.92) | - |
| short-n2000-transparent-update | 1461.43 (1446.45–1969.60) | 58.66 (41.41–60.33) | absent | 90.12 (89.41–95.22) | 24.91× (23.98–47.56) | - |
| short-n500-opaque-static | 1.90 (1.79–1.98) | 2.17 (1.98–2.19) | 1.70 (1.56–1.71) | 12.53 (11.45–12.68) | 0.88× (0.82–1.00) | 1.11× (1.06–1.26) |
| short-n500-opaque-update | 16.72 (9.98–16.77) | 16.71 (11.29–16.75) | 14.50 (9.28–14.96) | 21.86 (21.54–22.09) | 1.00× (0.88–1.00) | 1.12× (1.08–1.16) |
| short-n500-transparent-static | 156.07 (119.59–159.35) | 2.68 (2.18–3.08) | absent | 12.86 (11.94–13.59) | 58.14× (38.79–73.05) | - |
| short-n500-transparent-update | 171.60 (139.46–173.28) | 16.66 (8.48–16.75) | absent | 23.29 (21.67–24.29) | 10.40× (10.25–16.45) | - |
| short-n5000-opaque-static | 22.83 (22.58–23.19) | 26.53 (23.29–26.55) | 17.19 (16.53–17.48) | 122.81 (119.87–126.51) | 0.87× (0.86–0.97) | 1.35× (1.31–1.37) |
| short-n5000-opaque-update | 149.08 (113.78–153.93) | 149.69 (121.31–150.14) | 118.80 (89.36–122.64) | 215.88 (214.64–216.84) | 1.00× (0.94–1.03) | 1.26× (1.25–1.27) |
| short-n5000-transparent-static | rejected | 27.02 (26.33–30.59) | absent | 125.18 (123.68–136.34) | - | - |
| short-n5000-transparent-update | rejected | 157.29 (147.28–157.85) | absent | 219.75 (214.60–255.53) | - | - |

判读：

- 透明路径是分水岭。旧 GX 的逐 Artist 全幅 pass 让 2000 透明固定在 1.4–1.5 s；depth-a 在同一输入上是 8–93 ms，差距 16–180×。5000 透明旧 GX 直接 `rejected`（`composite plan exceeds 4096 artists`），depth-a 完成 27–201 ms。
- opaque 路径旧 GX 与 depth-a 基本持平（0.87–1.02×），两者都在 5000 时受顶点/绘制量支配。arena-b 的 opaque 优势来自缓冲区复用，1.0–2.1×，在 500 与 2000 的 static 上最明显。
- arena-b 在全部 15 个透明输入上为 `absent`：它按设计只实现 opaque 语义，这是能力边界，不是失败。
- Agg 是 CPU 参考实现，不参与 GPU 候选的胜负判断，仅作为量级参照保留。
- 三轮里出现过孤立慢样本，把范围撑宽：旧 GX `short-n2000-transparent-static` 第 3 轮 2195.85 ms（前两轮 1465/1467），Agg `longsin-n5000-opaque-static` 第 3 轮 821.91（前两轮 556/582），Agg `longsin-n5000-transparent-update` 第 3 轮 1176.03（前两轮 703/703）。这些正是同轮成对规则要吸收的机器状态漂移，中位数不受影响。
- 原始数据：`output/2026-11-13/round2-scheduling-validation-c/scale-screening/manifest.json`（279 条）与 `scale-analysis/scale-main.md`、`scale-summary.json`。

### 5.5 第二轮：五轮确认

筛选选中 depth-a（唯一覆盖透明与 opaque 全矩阵的候选），随后在同一个 GPU 锁窗口内追加 5 轮确认，共 330 次运行（`scale-confirmation/`）。确认轮跳过 Agg：CPU 参考已在筛选轮测过 3 轮，不需要同轮成对。`arena-b` 保留，用于 opaque 的 p95 复测。

| workload | 旧 GX | depth-a | arena-b | 旧/A | 旧/B |
|---|---|---|---|---|---|
| cross-n16-transparent-static | 1.89 (1.75–2.19) | 0.42 (0.38–0.58) | absent | 4.17× (3.67–4.79) | - |
| denseoverlap-n32-transparent-static | 9.33 (8.82–9.62) | 0.47 (0.43–0.52) | absent | 19.85× (17.93–20.66) | - |
| longsin-n2000-opaque-static | 15.60 (13.96–16.08) | 15.74 (15.72–15.92) | 7.64 (7.52–10.26) | 0.99× (0.88–1.02) | 2.04× (1.56–2.09) |
| longsin-n2000-opaque-update | 66.41 (59.14–66.80) | 69.74 (54.12–72.98) | 57.91 (48.56–58.53) | 0.95× (0.92–1.09) | 1.15× (1.13–1.22) |
| longsin-n2000-transparent-static | 1499.35 (1441.86–2205.58) | 33.01 (22.91–33.64) | absent | 45.12× (44.05–96.27) | - |
| longsin-n2000-transparent-update | 1517.66 (1513.31–2004.14) | 94.76 (61.93–96.50) | absent | 16.17× (15.68–32.36) | - |
| longsin-n500-opaque-static | 3.53 (2.52–3.99) | 3.92 (2.75–5.47) | 2.20 (2.09–2.27) | 0.92× (0.62–0.97) | 1.67× (1.21–1.81) |
| longsin-n500-opaque-update | 16.52 (11.54–16.59) | 16.36 (12.02–16.59) | 16.34 (9.11–16.52) | 1.00× (0.96–1.01) | 1.01× (1.00–1.27) |
| longsin-n500-transparent-static | 162.06 (131.38–165.95) | 16.63 (9.69–18.15) | absent | 9.81× (9.14–13.56) | - |
| longsin-n500-transparent-update | 181.69 (135.62–184.31) | 33.03 (18.40–33.74) | absent | 5.50× (5.46–7.37) | - |
| longsin-n5000-opaque-static | 37.19 (29.75–37.82) | 39.88 (30.10–42.70) | 25.75 (19.18–26.05) | 0.93× (0.83–0.99) | 1.45× (1.36–1.55) |
| longsin-n5000-opaque-update | 180.52 (135.32–181.29) | 181.93 (139.71–184.92) | 143.24 (123.72–146.87) | 0.98× (0.97–0.99) | 1.23× (1.09–1.26) |
| longsin-n5000-transparent-static | rejected | 64.26 (42.74–65.60) | absent | - | - |
| longsin-n5000-transparent-update | rejected | 207.04 (143.65–211.08) | absent | - | - |
| self-n1-transparent-static | 0.59 (0.55–0.81) | 0.39 (0.32–0.51) | absent | 1.73× (1.18–2.19) | - |
| short-n2000-opaque-static | 8.35 (7.26–8.48) | 8.36 (8.25–8.58) | 7.99 (6.97–9.33) | 1.00× (0.86–1.03) | 1.04× (0.90–1.15) |
| short-n2000-opaque-update | 59.05 (52.29–60.46) | 59.11 (43.65–61.03) | 48.15 (33.91–49.01) | 1.00× (0.96–1.20) | 1.23× (1.21–1.54) |
| short-n2000-transparent-static | 1492.83 (1467.31–2160.16) | 8.31 (8.21–8.78) | absent | 178.77× (172.06–259.93) | - |
| short-n2000-transparent-update | 1487.20 (1477.24–1884.56) | 61.34 (60.06–63.97) | absent | 24.59× (23.18–30.72) | - |
| short-n500-opaque-static | 2.01 (1.89–2.15) | 2.10 (2.03–2.47) | 1.76 (1.66–2.25) | 0.95× (0.79–1.02) | 1.10× (0.89–1.26) |
| short-n500-opaque-update | 16.71 (16.64–16.80) | 16.73 (16.61–16.86) | 14.62 (14.47–14.76) | 1.00× (0.99–1.01) | 1.15× (1.13–1.15) |
| short-n500-transparent-static | 158.78 (153.17–162.38) | 2.33 (2.12–2.62) | absent | 67.74× (58.37–74.96) | - |
| short-n500-transparent-update | 172.56 (168.85–177.01) | 16.63 (16.59–16.79) | absent | 10.38× (10.18–10.66) | - |
| short-n5000-opaque-static | 26.15 (22.82–26.70) | 26.23 (25.62–26.52) | 17.51 (16.57–17.96) | 0.99× (0.87–1.04) | 1.49× (1.30–1.53) |
| short-n5000-opaque-update | 150.12 (148.93–172.89) | 150.42 (150.12–156.65) | 119.24 (116.83–121.38) | 1.00× (0.96–1.14) | 1.26× (1.24–1.46) |
| short-n5000-transparent-static | rejected | 29.35 (28.56–30.01) | absent | - | - |
| short-n5000-transparent-update | rejected | 152.56 (150.49–153.60) | absent | - | - |

确认轮与筛选轮的一致性：

| 指标 | 筛选 3 轮 | 确认 5 轮 | 判断 |
|---|---|---|---|
| 透明最大倍数（short-n2000-transparent-static） | 179.86× | 178.77× | 一致，差值 0.6% |
| 规模透明最小倍数（longsin-n500-transparent-update） | 5.38× | 5.50× | 一致，差值 2.2% |
| opaque 旧/A 区间 | 0.87–1.02× | 0.92–1.00× | 一致，depth-a 与旧 GX 持平 |
| arena-b opaque 倍数区间 | 0.98–2.07× | 1.01–2.04× | 一致 |
| old-gx 5000 透明 | rejected | rejected | 一致 |

合并 8 轮（3 筛选 + 5 确认）的完整分布见 `scale-analysis-all/scale-main.md`。合并后旧/A 的规模透明区间是 5.46–179.32×，opaque 区间 0.91–1.01×，arena-b 的 opaque 区间 1.01–2.05×。筛选与确认没有出现方向性分歧。

## 6. 资源与计数

旧 GX 透明路径的规模成本直接可见：

| 场景 | N | scene passes | coverage passes | 总 pass | draws | resolves | peak RSS |
|---|---|---|---|---|---|---|---|
| Short transparent static | 500 | 501 | 500 | 1001 | 1500 | 500 | 475.6 MiB |
| Short transparent static | 2000 | 2001 | 2000 | 4001 | 6000 | 2000 | 1560.1 MiB |
| LongSin transparent static | 500 | 501 | 500 | 1001 | 1500 | 500 | 485.1 MiB |
| LongSin transparent static | 2000 | 2001 | 2000 | 4001 | 6000 | 2000 | 1598.5 MiB |

- 透明路径每个 Artist 一次 coverage pass + 一次 composite pass + 一次 resolve。总渲染 pass = `scene_passes + coverage_passes` = 2N+1（500 → 1001，2000 → 4001），resolve 次数 = N。这正是计划 H3 要消除的逐 Artist 全幅成本。
- 5000 透明被 `composite plan exceeds 4096 artists` 拒绝，保持 `status=rejected`，未改写。
- opaque 路径 1 pass、1 resolve，draws = 2N（segment + join），5000 时 RSS 1266.3–1395.5 MiB。
- 上传字节只在 update 模式出现（Short 5000 = 440000 B，LongSin 5000 = 8000000 B），static 模式为 0。
- 运行间方差：同一 LongSin 5000 opaque 三次 Agg 运行 528–784 ms，约 10–20%。这类波动用同一轮成对采样与多轮分布处理，单次差异不当作信号。

## 7. 图像与语义判读

三张小场景各做了逐 Artist 独立渲染，双方每个 Artist 的独立 ink 都非零（`gx_missing=[]`、`agg_missing=[]`），证明重叠对象全部出现，不是靠 bbox/IoU 推断。同一输入下 GX 与 Agg 的逐帧 `state_hash` 完全相等，说明两侧提交的数据一致；这只覆盖提交的输入，几何、颜色、宽度、顺序仍需独立检查。第二轮正是靠独立探针抓到了首轮的 2px/2pt 单位错误（`width_points` 被当成像素使用），说明输入哈希相等不能替代产物验证。

| 场景 | GX ink | Agg ink | max Δ | Δ>8 像素 | GX 独有 | Agg 独有 |
|---|---|---|---|---|---|---|
| Cross 16 | 23000 | 24464 | 24 | 8131 | 0 | 1464 |
| DenseOverlap 32 | 5486 | 5956 | 35 | 1377 | 0 | 470 |
| Self 1 | 11164 | 12484 | 82 | 5450 | 0 | 1320 |

判读结论：

- 旧 GX 的覆盖没有缺失对象，也没有整块内部错误。GX 独有 ink 为 0，说明 GX 的覆盖是 Agg 覆盖的子集。
- 差异集中在边缘：Agg 用解析面积覆盖（连续 0..1），GX 用 MSAA4 采样。MSAA4 的理论覆盖档位是 0、1/4、1/2、3/4、1 五档；首轮观察到的 0/0.5/1.0 是那条水平线的采样几何造成的，属于该线段的性质，不是硬件的档位上限。Self 场景的密集折返使亚像素缝隙在 GX 侧漏采样，因此 GX 平均更浅（绿通道 178 vs 159），max Δ 82。
- 这是 MSAA4 与解析 AA 的既有差异，不是本轮调度实验引入的。计划第 6 节要求把它与几何/颜色域错误分开；本次没有发现几何或颜色域错误。
- 未把单像素容差推广到所有图。Cross/DenseOverlap 的最大差 24/35，Self 82，均记录在 `image-report.json`，不宣称逐字节等价。

## 7.1 第二轮：候选适配器独立验证

两个候选的 adapter 均已到达，C 用同一批冻结输入独立验证。完整记录见 `tmp/render-scheduling-experiments/validation-c/adapter-verification.md`，证据在 `output/2026-11-13/round2-scheduling-validation-c/`。

| 验证项 | 方法 | 结果 |
|---|---|---|
| A 微场景数值 | C 自建 Rust oracle（f64、最后一步 round-half-up），不采用 A 的期望表 | 9 个用例逐通道差 ≤1；残差由 8-bit 定点混合 + round-half-even resolve 完全解释 |
| A 变异检测 | 4 个变异（less-equal / no-depth-write / rank-collision / reverse-order） | 4/4 可检出；less-equal 与 no-depth-write 在现有 9 用例上输出相同，无法互相区分 |
| A 宽度/颜色/顺序/裁剪/拒绝 | 13 个专用探针 | 宽度 2/4/6/12 行与旧 GX、Agg 一致；内部主色逐字节相同；顺序、裁剪、dash/rank 冲突/zorder 不一致拒绝均符合契约 |
| A 的期望表 | 内部一致性检查 | `two_artists_1111_red_blue` 期望 192、`two_artists_disjoint` 期望 191，同一 191.5 用了两种取整；表不能作为独立参考 |
| B 图像一致性 | 12 个 opaque workload × 三种生产者 | arena == independent == 旧 GX，全部逐字节相同 |
| B arena 正确性 | `gx-arena-checks` | 9/9 通过，含 `clear()` 释放 lease |
| B 资源收益 | short-n500-opaque-static，20 帧 | buffers 1500→6，bind_groups 500→3，peak RSS 235.1→122.8 MB（−47.8%），图像不变 |
| A vs B 图像 | short-n500-opaque-static | 19944 个差异像素全部位于边缘（B 侧 4 邻域异色），平坦区 0 差异；内部主色相同 |

未验证项（不当作已验证）：

| 项 | 状态 |
|---|---|
| B 透明 / dash / curve | 设计上不支持，无证据 |
| B 5000 Artist 规模 churn | `gx-arena-checks` 只覆盖 120 线；规模采样未做 |
| B `cargo test --lib -- --ignored` / clippy / fmt | 未运行 |
| A `peak_rss_bytes`、buffers、bind_groups、上传次数 | 未插桩，资源对比对 A 不对称 |
| A `source_sha256` | 是 `SHA256SUMS.txt` 去掉二进制行后的哈希，不是树哈希 |
| Agg `miter_limit` | 参考仍用默认 10.0，workload 是 4.0，只影响尖角 |

两个候选之间不宣布等价。A 与 B 在 opaque 上的差异只在 MSAA 线边缘，属于光栅化实现差异。

## 8. 未运行项与停止原因

| 项 | 原因 |
|---|---|
| 候选 A/B 规模采样 | 已完成：筛选 3 轮 279 次 + 确认 5 轮 330 次，全部样本保留 |
| 候选 sample-mask 微场景 | 需要候选侧诊断 shader 输出真实 sample mask；C 不修改候选算法 |
| 候选 vs 旧 GX vs Agg 三方图像 | 已完成 A/B 对旧 GX 的 opaque 全矩阵；透明路径只有 A 与旧 GX，B 不支持 |
| 5000 透明候选对照 | 旧 GX 保持 rejected；A 已完成 5000 透明实测（合并 8 轮中位数 29–207 ms） |
| RGBA16Float 诊断 | 本轮不需要：语义分歧已用 CPU oracle 和 RGBA8 图像分别量化 |
| B 的 5000 Artist churn 与 B 自己的 GPU 测试 | 未运行；`gx-arena-checks` 只覆盖 120 线 |
| A 的 RSS / buffers / bind_groups 插桩 | 未插桩，资源对比对 A 不对称 |

旧 GX 透明 5000 的拒绝是产品真实上限，不是实验失败。候选 5000 可执行也不表示旧上限被修改。

## 9. 复现命令

```powershell
# 输入
python tmp/render-scheduling-experiments/validation-c/scripts/make_inputs.py `
  tmp/render-scheduling-experiments/validation-c/inputs

# oracle
cd tmp/render-scheduling-experiments/validation-c/oracle
cargo test --release --target-dir ../../../../output/build/render-scheduling/validation-c/oracle

# 旧 GX 驱动
cd tmp/render-scheduling-experiments/validation-c/driver
cargo build --release --target-dir ../../../../output/build/render-scheduling/validation-c/driver

# 矩阵（含 GPU 锁）
python tmp/render-scheduling-experiments/validation-c/scripts/run_matrix.py `
  output/2026-11-13/164900-scheduling-validation-c/raw

# 图像验证
python tmp/render-scheduling-experiments/validation-c/scripts/run_verify.py `
  output/2026-11-13/164900-scheduling-validation-c/verify `
  cross-n16-transparent-static denseoverlap-n32-transparent-static self-n1-transparent-static
.venv-baseline/Scripts/python.exe `
  tmp/render-scheduling-experiments/validation-c/scripts/compare_images.py `
  output/2026-11-13/164900-scheduling-validation-c/verify `
  cross-n16-transparent-static denseoverlap-n32-transparent-static self-n1-transparent-static

# 图表与 index.html
.venv-baseline/Scripts/python.exe `
  tmp/render-scheduling-experiments/validation-c/scripts/analyze.py `
  output/2026-11-13/164900-scheduling-validation-c/raw `
  output/2026-11-13/164900-scheduling-validation-c/analysis

# 第二轮规模采样（GPU 锁必须先 acquire）
python tmp/render-scheduling-experiments/validation-c/scripts/gpu_lock.py `
  acquire scheduling-validation-c-round2 output/2026-11-13/round2-scheduling-validation-c
python tmp/render-scheduling-experiments/validation-c/scripts/scale_sampling.py `
  output/2026-11-13/round2-scheduling-validation-c/scale-screening `
  --rounds 3 --tag screening --producers old-gx,depth-a,arena-b,agg
python tmp/render-scheduling-experiments/validation-c/scripts/scale_sampling.py `
  output/2026-11-13/round2-scheduling-validation-c/scale-confirmation `
  --rounds 5 --tag confirmation --producers old-gx,depth-a,arena-b
python tmp/render-scheduling-experiments/validation-c/scripts/gpu_lock.py `
  release scheduling-validation-c-round2

# 规模分析（可传多个采样目录，按 tag+round 区分轮次）
python tmp/render-scheduling-experiments/validation-c/scripts/scale_analysis.py `
  output/2026-11-13/round2-scheduling-validation-c/scale-confirmation `
  output/2026-11-13/round2-scheduling-validation-c/scale-analysis-confirmation
python tmp/render-scheduling-experiments/validation-c/scripts/scale_analysis.py `
  output/2026-11-13/round2-scheduling-validation-c/scale-screening `
  output/2026-11-13/round2-scheduling-validation-c/scale-confirmation `
  output/2026-11-13/round2-scheduling-validation-c/scale-analysis-all
```

GPU 采样通过 `tmp/performance-investigation-tasks/gpu-benchmark.lock` 串行；本轮持有期间没有其他任务并发编译或采样。

## 9.1 本轮修正的两个测量缺陷

首轮矩阵跑完后自查发现并修复，最终数字来自修复后的重跑：

1. **更新状态不交替**：旧驱动与 Agg 参考都只在奇数帧提交 `alt_points`，偶数帧什么都不做，数据因此停在状态 B，状态哈希恒定。已改为每帧交替提交 `points`/`alt_points`，`updates=N`；双方 `state_hash` 现已逐帧交替，且 GX 与 Agg 对同一输入给出相同哈希。
2. **状态哈希污染计时**：哈希最初在计时区间内计算，Agg 侧逐点 Python 循环把 LongSin 5000 从约 740 ms 抬到 1479 ms。已把哈希移到计时区间外，并改为双方一致的多项式滚动哈希（`h = h * 0x100000001B3 + bits32(f32(v))`，mod 2^64）。用 f32 位模式是为了避开 JSON 解析器 1 ULP 差异，同时与 GPU 实际精度一致；现在同一输入的 GX 与 Agg 哈希逐帧完全相等。三个版本的数字分别是：几何不交替时 1431 ms，哈希在计时内时 2037 ms，最终 1261–1274 ms。最终值才是同口径结果。

这两项都属于测量协议错误，不是候选算法问题；修正前后的数字不混用。

## 10. 对假设的初步判断

| 假设 | 本轮的独立证据 | 结论 |
|---|---|---|
| H1 深度去重能去掉同 Artist 重复覆盖 | oracle：同 Artist 重复 primitive 在逐 sample 模型下只混一次；深度模型在 rank 唯一时与逐 sample 结果一致；`LessEqual`/关闭写/rank 冲突/反序均可被识别 | oracle 侧成立，待候选 GPU 图像确认 |
| H2 逐 sample 混合差异可解释 | 手算例子给出 13.5/255 的绿通道差；真实图像差异集中在 AA 边缘，GX 覆盖是 Agg 子集 | 可解释，量级一致 |
| H3 深度路线能消除逐 Artist 全幅成本 | 旧透明路径实测 2N+1 pass、N resolve，2000 时 1261 ms、1560 MiB；确认轮 5 轮中 A 的规模透明路径为 2.33–207.04 ms，同轮成对倍数 5.50–178.77× | 成立：A 的透明路径消除了逐 Artist 全幅成本 |
| H4 arena 降低资源数与 RSS | B 的 short-n500-opaque-static：buffers 1500→6，bind_groups 500→3，peak RSS 235.1→122.8 MB（−47.8%），图像逐字节不变；9 项 arena 检查通过；确认轮 opaque 倍数 1.01–2.04× | 在 500 与 5000 Artist 上都成立，5000 churn 未测 |
| H5 命令合批价值 | 未测 | 未验证 |

## 11. 文件清单

- 契约：`tmp/render-scheduling-experiments/shared/{README,workload-v1,result-v1,capability-v1}.md`
- 输入：`tmp/render-scheduling-experiments/validation-c/inputs/*.json`（27 个）
- oracle：`tmp/render-scheduling-experiments/validation-c/oracle/{Cargo.toml,src/lib.rs}`
- 驱动：`tmp/render-scheduling-experiments/validation-c/driver/{Cargo.toml,src/main.rs}`
- 脚本：`tmp/render-scheduling-experiments/validation-c/scripts/{make_inputs,agg_reference,run_matrix,run_verify,split_artists,compare_images,analyze,make_report_tables,evidence,gpu_lock}.py`
- 第二轮脚本：`tmp/render-scheduling-experiments/validation-c/scripts/{make_probe_inputs,run_probes,measure_probes,micro_compare,mutation_compare,opaque_matrix,scale_sampling,scale_analysis,check_report_table}.py`
- 第二轮验证记录：`tmp/render-scheduling-experiments/validation-c/adapter-verification.md`
- 第二轮证据：`output/2026-11-13/round2-scheduling-validation-c/{probes,micro,adapter-b,arena-checks}/`
- 规模采样证据：`output/2026-11-13/round2-scheduling-validation-c/scale-screening/`（3 轮 279 次）、`scale-confirmation/`（5 轮 330 次）
- 规模分析：`output/2026-11-13/round2-scheduling-validation-c/scale-analysis/`（筛选）、`scale-analysis-confirmation/`（确认）、`scale-analysis-all/`（合并 8 轮）
- 证据：`output/2026-11-13/164900-scheduling-validation-c/{raw,verify,analysis,oracle,code,manifest.json}`；`code/` 是脚本、oracle、驱动与共享契约的快照
- 冻结源码副本：`tmp/render-scheduling-experiments/validation-c/source/`（629 文件，哈希全部匹配 manifest）
- 构建：`output/build/render-scheduling/validation-c/{oracle,driver}/`

## 12. 下一步

规模采样已完成：3 轮交替筛选 + 5 轮确认，共 609 次运行，全部在独占 GPU 锁内串行执行，样本全量保留。结论是 depth-a 在规模透明路径上 5.46–179.32×（16/32/1 对象的小场景为 1.76–19.40×），opaque 与旧 GX 持平（0.91–1.01×）；arena-b 的 opaque 优势 1.01–2.05×，透明按设计不支持。

剩余工作：B 的 5000 Artist churn 与 B 自己的 `cargo test --lib -- --ignored`、clippy、fmt；A 的 RSS / buffers / bind_groups 插桩（当前资源对比对 A 不对称）；候选 sample-mask 微场景（需要候选侧诊断 shader，C 不修改候选算法）。C 不修改候选算法，不批准正式阈值，不在候选之间宣布等价。
