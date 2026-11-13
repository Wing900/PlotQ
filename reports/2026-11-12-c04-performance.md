# C04 复合路径配对测速：更新协议修正（2026-11-12）

**最新执行补充：主代理已按用户明确要求完成对称协议下的新5轮配对。** 证据为`output/2026-11-12/220508-c04-owner-acceptance/paired/`：alpha的Agg/GX各轮p50中位数为0.998/2.095ms，speedup中位0.481；geometry为1.081/4.344ms，speedup中位0.249。更新掩码和逐帧次数完全对称，两侧计时均无像素读回；现有两负载每轮GX都慢于Agg。完整结论见 [owner验收报告](2026-11-12-c04-owner-acceptance.md)。以下正文保留协议修正时的交接，“尚未重测”描述的是该历史时间点，已由本次执行补齐；仍不批准性能PASS。

本轮只修配对测速的更新动作口径，不改端点、描边 WGSL、折线算法或 C05。
没有执行新的配对采样：复测需要用户明确授权，复审文件不授予运行权限。

## 1. 结论

- 旧运行 `output/2026-11-12/210628-c04-composite-paired/` 保留在磁盘上，
  标记为**更新动作不对称的历史测量**。它的 speedup（alpha 0.257、
  geometry 0.135）来自“Agg 每次翻转给全部 artist 重设 data/path、GX 只为
  几何变化者提交”的协议，不能当作公平加速比，也不能与新协议结果混用。
- 两侧入口现在都在计时前从同一份冻结输入独立推导每 artist 变化掩码，
  计时内只更新实际变化的 data/path/alpha，并逐帧记录三类更新次数。
  runner 校验两侧掩码、逐帧次数与负载语义，不对称即拒绝整轮。
- 端点仍是 `update_and_draw_to_render_target_completion`，循环内零像素
  读回、零出图。没有通过改端点、删慢帧或择优轮次来改善数字。
- 对称协议下的新数字尚未产生。`min_speedup`、内存预算、冻结基线仍为
  `null`；阶段四保持 REVIEW_REQUIRED，不批准 PASS。

## 2. 端点与两侧更新协议

**端点**：`update_and_draw_to_render_target_completion`。计时区间从状态
提交开始，到 render target 绘制完成为止。

| | 候选（GX） | 基线（Agg） |
|---|---|---|
| 可执行 | `output/build/cargo/release/c04-composite-paired.exe`（release only） | `.venv-baseline/Scripts/python.exe` + Matplotlib 3.11.2 |
| 计时内容 | 变化字段的 `commit` / alpha 赋值 + `draw_frame_composite` + `wait_for_last_draw(10 s)` | 变化字段的 `set_data`/`set_path`/`set_alpha` + `canvas.draw()` |
| 更新来源 | 计时前从 `artists`/`artists_alt` 推导 `change_mask` | 同一份输入，独立推导 |
| 逐帧计数 | `update_counts[i] = {data_updates, path_updates, alpha_updates}` | 同左 |
| 循环内读回 | 无 | 无 |
| 循环内 PNG/写盘 | 无 | 无 |
| present/vsync | 无（离屏） | 无（离屏） |

两侧只读 workload 文件，不读对方输出。掩码在计时前生成；计时内只按掩码
更新变化字段，并把实际次数写入记录。

## 3. 输入、掩码与校验

冻结输入保持不变（生成器：`benchmark/make_timing_inputs.py`，已存在则
校验不覆盖）：

- `scenes/timing-alpha.json` sha256 `fa12b995682c4656dceba8efc28466466badea36258d6df95d829547902332cf`
- `scenes/timing-geometry.json` sha256 `e107c5d34b0215e74c11a1375ad46af71d1540947801e2159c7d3ce831690b50`

两条负载共用 5 个 artist，640x480、dpi 100、MSAA4、白底；5 帧 warmup +
40 帧测量。循环从 `artists` 开始，下一帧提交 `artists_alt`，之后逐帧交替；
warmup 至少 1 帧，因此每个测量帧都提交其中一个状态。

| 负载 | 掩码 | 每帧更新次数（两侧相同） |
|---|---|---|
| `composite-alpha` | 5 个 artist 的 alpha 改变；data/path 全为 false | data 0 / path 0 / alpha 5 |
| `composite-geometry` | 4 条线的 data 改变、1 条路径的 path 改变；alpha 全为 false | data 4 / path 1 / alpha 0 |

`run_paired.py` 现在强制：

- 两侧 `change_mask` 逐项相等，slot 与 kind 和 workload 声明一致；
- 两侧 `update_counts` 逐帧相等；
- 每个测量帧的三类次数等于掩码求和；
- alpha 负载的 data/path 总数为 0、alpha 总数大于 0；
- geometry 负载的 alpha 总数为 0、几何更新总数大于 0。

候选侧另有逐帧契约门：5 层全部绘制、`buffer_creations == 0`、零读回；
alpha 负载要求 `curve_expansions == 0 && point_upload_bytes == 0`，
geometry 负载要求 `curve_expansions == 1 && point_upload_bytes > 0`。

**仍缺的矩阵**：当前只有这一个 5-artist 场景，不能代替原计划的
small/dense 场景与 static/pan/update 三种更新模式的完整矩阵；这些组合
仍未实现、未测量。

## 4. 历史测量（`210628`，更新动作不对称）

以下数字保持原样，只作为历史记录。该运行的 Agg 侧在 alpha 负载里也为
全部 artist 执行了 `set_data`/`set_path`，GX 侧没有；两侧更新动作不同，
speedup 不能作为公平性能结论。

### 4.1 `composite-alpha`（历史）

| 轮 | 顺序 | Agg 中位 | GX 中位 | speedup | p95 speedup |
|---|---|---|---|---|---|
| 0 | baseline → candidate | 1.030 ms | 4.011 ms | 0.257 | 0.286 |
| 1 | candidate → baseline | 1.090 ms | 3.956 ms | 0.276 | 0.256 |
| 2 | baseline → candidate | 1.025 ms | 3.752 ms | 0.273 | 0.255 |
| 3 | candidate → baseline | 0.976 ms | 3.852 ms | 0.253 | 0.275 |
| 4 | baseline → candidate | 0.920 ms | 3.841 ms | 0.239 | 0.230 |

### 4.2 `composite-geometry`（历史）

| 轮 | 顺序 | Agg 中位 | GX 中位 | speedup | p95 speedup |
|---|---|---|---|---|---|
| 0 | baseline → candidate | 1.016 ms | 7.427 ms | 0.137 | 0.151 |
| 1 | candidate → baseline | 1.021 ms | 7.542 ms | 0.135 | 0.144 |
| 2 | baseline → candidate | 1.000 ms | 7.571 ms | 0.132 | 0.118 |
| 3 | candidate → baseline | 0.945 ms | 7.963 ms | 0.119 | 0.129 |
| 4 | baseline → candidate | 1.065 ms | 7.237 ms | 0.147 | 0.138 |

运行目录 `output/2026-11-12/210628-c04-composite-paired/` 不覆盖、不改名；
20 条采样、20 份日志、2 组一致性图、`performance.json`/`.md` 全部保留。

## 5. 解释边界

- 复合路径按 artist 逐个执行 coverage pass 与 composite pass，5 层对应
  10 个 render pass 加一次 scene clear；Agg 对每个 artist 只栅格化一次。
  这是两侧的结构差异，可由报告计数直接核对。
- 历史 geometry 与 alpha 的耗时差不能仅凭 `curve_expansions` /
  `point_upload_bytes` 计数归因；需要阶段级诊断，本轮不做因果结论。
- 进程峰值 RSS 包含设备、驱动、分配器与运行时开销；当前 executor 逐层
  复用同一个 coverage scratch。RSS 不等于纹理分配或 VRAM 占用，现有记录
  无法把这些来源分解，不能写成“主要来自每层覆盖目标”。
- 以上都不构成优化结论；没有冻结的性能预算，本轮不判断“够快/不够快”。

## 6. 静态检查与复现

静态检查（最终树，本轮执行）：

```text
cargo fmt --all -- --check                                                             exit 0
cargo clippy --workspace --all-targets --all-features --locked --offline --jobs 2 -- -D warnings  exit 0
cargo fmt --manifest-path experiments/2026-11-12-c04-order-clip/gx-driver/Cargo.toml -- --check  exit 0
gx-driver: cargo clippy --offline --all-targets -- -D warnings                          exit 0
.venv-baseline/Scripts/python.exe -m py_compile benchmark/{run_paired,make_timing_inputs}.py reference/paired_agg_composite.py  exit 0
```

复现命令（重测需用户明确授权；输出目录必须不存在）：

```text
# 冻结输入（已存在则只校验）
.venv-baseline/Scripts/python.exe experiments/2026-11-12-c04-order-clip/benchmark/make_timing_inputs.py

# release 候选
cargo build --release --offline --jobs 2 \
  --manifest-path experiments/2026-11-12-c04-order-clip/gx-driver/Cargo.toml \
  --bin c04-composite-paired

# 对称协议，至少 5 轮交替，写入新目录
.venv-baseline/Scripts/python.exe experiments/2026-11-12-c04-order-clip/benchmark/run_paired.py \
  --run output/2026-11-12/<new-stamp>-c04-composite-paired --rounds 5
```

`run_paired.py` 仍要求输出目录不存在、候选二进制比最新源文件新、每轮
`input_sha256` 一致、候选 `source_identity.verified == "unchanged"`、
两侧零读回；新增掩码与逐帧更新次数校验。获授权重测时，新报告必须记录
采集期间是否有其他助手的构建或实验造成争用；全部轮次与样本保留，异常轮
不得静默删除。

## 7. 证据与边界

- 历史运行：`output/2026-11-12/210628-c04-composite-paired/`（更新动作
  不对称，保留，不覆盖）。
- 历史身份：`source_sha256 049cf44464ba8621...`（111 文件）、
  `program_sha256 aab1ee6dd2f2bbd8...`（9 文件）、
  `lock_sha256 e56b8725b2550032...`、`executable_sha256
  71c1353d95520ba3...`；10 条候选记录全部 `verified = unchanged`。
- 本轮没有新运行目录、没有新采样；旧证据仍绑定原始哈希与原始源码。
- 未覆盖：small/dense 与 static/pan/update 完整矩阵、窗口 present/vsync、
  present 失败注入后的重试、阈值/内存预算冻结、跨机器重复采样。


2026-11-13 后续主代理实测：碎片上传与逐层 coverage/composite 成本已量化；隔离 batch spike 对 geometry 有三轮同方向收益，尚未进入产品。详见 [性能归因报告](2026-11-13-c04-performance-diagnosis.md)。
