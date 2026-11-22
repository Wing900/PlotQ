# GX resident text：Atlas 与可见窗口验收

**最终结论：PASS，可签收。** 范围为本轮 Resident 文字内核的 Atlas、Windows / DX12 Surface 渲染正确性、调度和相对 T3 性能；原阈值不变。下方保留修复前的证据。

## 产品代码复验

Surface / Offscreen 的 `draw_frame_with_resident_text` 已接入产品构建。非空标签须先调用 `init_resident_text`；未初始化会显式报错，避免静默提交无字画面。原有 T3 批次接口保持不变，本次未迁移其调用方。

- 无 `test-hooks` 的 `cargo check --offline --release -p matplotlib-gx-core --features gpu-text,experimental-depth` 通过。
- 开启 `GX_GPU_TESTS=1` 后，Release 的 `gx_resident_{abi,overlay,parameter_frames,rotation}_contract` 与 `gx_surface_resident_frame_contract` 共 64 项通过（含 Atlas GPU 和未初始化回归）。
- 沿用下文成对测试、原阈值与三轮采样：12,600/12,600 帧提交，53/53 个快照零像素差异。Resident/T3 p50/p95：0.25 px 平移 0.284/0.275，1 px 平移 0.327/0.327，全量更新 0.967/0.990。
- 最新成对复验日志、帧数据和快照位于 `output/text-core-product-acceptance/`；产品构建和回归日志位于 `output/text-core-acceptance/product-{check,regression}.log`。

## 最终签收复验

| 门槛 | 最终结果 |
|---|---|
| Atlas 扩容、复用、上限和恢复 | PASS；GPU 像素回归通过。 |
| 窗口调度 | PASS；静止无上传、平移仅更新 Label 参数，1%/10%/100% 更新范围符合预期，共 6300 帧。 |
| Surface 像素 | PASS；21/21 组 T3 对照、12/12 连续静止帧、20/20 resize/minimize/restore 图像逐像素一致。回读覆盖送交 present 的纹理，不覆盖桌面合成器时序。 |
| 同窗口成对性能 | PASS；12,600 / 12,600 帧提交。0.25 px 平移 p50/p95 比值 0.362/0.400；1 px 平移 0.335/0.547；全量更新 1.063/0.941（各为三轮 Resident/T3 配对比值中位数）。 |
| Release 回归 | PASS；ABI 13、Atlas 25、参数帧 7、旋转 8、隐藏 Surface 1。 |

修复：按 T3 的垂直 hinting 与行取整次序计算水平文字位置；旋转字形在最终设备坐标取整；窗口高度变化使旧布局 Uniform 失效；Surface prepare 直接借用已拥有的标签向量，去掉逐帧重复 clone。ABI 测试统一 CRLF/LF 后核对原有绑定声明。

最终证据（`output/text-core-acceptance/`）：`closeout-final.log`、`surface-paired.csv`、`surface-*-resident.ppm`、`surface-*-t3.ppm`、`scheduling-final.log`、`surface-resident.csv`、`regression-final.log`、`atlas-final.log`。最终运行使用 `--features gpu-text,experimental-depth,test-hooks`，下列复跑命令可沿用该 feature 组合。

| 门槛 | 判定 | 证据 |
|---|---|---|
| Atlas 扩容与像素 | PASS | 12/24/48/96 px 英文、数字、中文。首批标签所在区域逐像素不变；最后一帧与未经历扩容的独立 Atlas 全图逐像素一致。实际边长 64 → 512 → 1024。 |
| Atlas 复用与上限 | PASS（Atlas 资源口径） | 12 次切换、删除及重新加入均匹配对应参考帧，累计 Mask upload calls 保持 40，驻留 120 个 glyph variants、297,334 B，预算 1,048,576 B。64 px 上限触发 typed `Atlas(AllPinned)`，同一 Renderer 下一帧恢复并匹配原图。未将 Atlas 驻留值作为总进程内存或 Descriptor 数量。 |
| 可见窗口静止、正负平移 | PASS（调度） | 每场景 900 帧；静止无上传，0.25 px/1 px 平移无 Glyph Rewrite、Instance、Descriptor、Mask 或 Order 上传，仅 240,000 B/帧 Label 参数。 |
| 更新与缩放 | PASS（数字更新调度）；NOT_RUN（窗口像素） | 1%/10%/100% 重写 100/1,000/10,000 行；合并上传 3,168/31,968/319,968 B，均无 Descriptor/Mask 上传。缩放帧均发布，字号变化出现 Instance 和 Descriptor 上传，未重传 Mask；旋转和裁剪实际走窗口路径，但未对呈现图像采样。 |
| 窗口生命周期 | PASS（提交）；NOT_RUN（窗口像素） | 可见窗口实测 20 次 resize/minimize/restore；最小化由宿主按 0×0 传给 Renderer，跳过且没有旧 receipt；恢复后的客户端尺寸与 resize 一致，首帧提交并发布。未用逐帧图像验证闪烁、丢字、裁剪或恢复后的坐标。 |
| 窗口速度收益与全量更新回退 | NOT_RUN | 已采集 Resident 数据；没有同窗口路径、同场景的 T3 对照。既有 1.98/7.43 ms 不纳入判定；全量更新需在采集 T3 前定回退阈值。 |

## 收口补测门槛（采集前固定）

同 Surface、同 DX12 device、同尺寸和可见场景。3 轮交替 Resident/T3 顺序，采样前各预热 120 帧，每轮保留 300 帧。以每轮 Resident/T3 的 p50、p95 比值取中位数：0.25 px 和 1 px 平移 p50 均须 ≤0.80、p95 均须 ≤1.10；100% 数字更新 p50、p95 均须 ≤1.10。性能计时不得包含快照回读。视觉帧必须含墨迹；T3 与 Resident 的同输入 GPU Surface 图像逐像素匹配，连续静止帧与生命周期各恢复帧不得丢失内容。Surface 回读覆盖送交 present 的纹理，不测桌面合成器时序。

## 修复前的收口补测结果

同一可见 Surface、DX12 Device 和 Immediate PresentMode，性能计时不含像素回读。7 个场景 × 2 路 × 3 轮 × 300 帧，**12,600 / 12,600** 帧均提交。以下为每轮配对比值的中位数（Resident/T3）。

| 场景 | p50 | p95 | 判定 |
|---|---:|---:|---|
| 0.25 px 平移 | 0.482 | 0.655 | PASS |
| 1 px 平移 | 0.411 | 0.888 | PASS |
| 100% 更新 | 1.072 | 1.171 | **FAIL：p95 > 1.10** |

- **跨路径像素 FAIL。** 21 组 Surface 对照中，19 组相差 48 px；已核对静止、亚像素平移和缩放各一组，差异框均落在旋转标题区 (1111, 556)–(1122, 559)。另两组缩放分别差 112,221 / 40,627 px。差异尚未归因到某条渲染路径。
- **稳态与恢复。** 连续静止帧 12/12 匹配；实际窗口 20/20 恢复提交成功，回读尺寸正确。原尺寸 10/10 匹配原图，缩小尺寸 10/10 与对应 T3 图各差 5,804 px。回读验证送交 present 的纹理，未验证桌面合成器时序。
- 修复前先用单标签隔离旋转裁剪，以及字号、分数坐标、窗口边界；全量更新补 CPU 阶段计时，复验沿用原阈值。

复跑（先设置下文环境变量）：

```bash
GX_VISIBLE_TEXT_ACCEPTANCE=1 GX_TEXT_CLOSEOUT=1 cargo test --release --offline \
  -p matplotlib-gx-core --features gpu-text,test-hooks \
  --test gx_surface_resident_frame_contract -- --nocapture \
  2>&1 | tee "$GX_TEXT_ACCEPTANCE_OUT/closeout.log"
```

原始数据：`output/text-core-acceptance/surface-paired.csv`、`closeout.log`、`surface-*-resident.ppm`、`surface-*-t3.ppm`。补测后隐藏 Surface 冒烟回归通过。

## Release 窗口样本

Windows / DX12，1160×900，`Immediate`，5000 个双数字标签和一个带裁剪的旋转标题。每场景、每轮预热 120 帧，保留 300 帧，3 轮；全部 6300 个记录帧均发布。表中是各轮 p50、p95 的最小值至最大值，单位 ms。CPU 时间包含 surface draw call（含 acquire、encode、submit、present），不含调用者的场景构造，也不代表 GPU 时间。

| 场景 | p50 | p95 |
|---|---:|---:|
| 静止 | 0.806–1.428 | 1.807–2.163 |
| 0.25 px 平移 | 1.113–1.775 | 1.888–3.089 |
| 1 px 平移 | 1.116–2.046 | 2.245–3.701 |
| 1% 更新 | 2.451–4.833 | 4.643–7.179 |
| 10% 更新 | 2.598–5.255 | 4.139–7.838 |
| 100% 更新 | 3.484–7.152 | 6.335–9.648 |
| 缩放 | 1.172–2.183 | 4.342–8.481 |

独立回归：Atlas 25、parameter frame 7、rotation 8、隐藏 Surface 1，全部通过。parameter frame 和 rotation 属于离屏像素对照，不能替代窗口呈现证据。

## 复跑（Git Bash，仓库根目录）

```bash
export GX_GPU_TESTS=1
export GX_TEXT_ACCEPTANCE_OUT="$(pwd -W)/output/text-core-acceptance"
mkdir -p "$GX_TEXT_ACCEPTANCE_OUT"
set -o pipefail
cargo test --release --offline -p matplotlib-gx-core --features gpu-text,test-hooks \
  --test gx_resident_overlay_contract mixed_real_glyphs -- --nocapture \
  2>&1 | tee "$GX_TEXT_ACCEPTANCE_OUT/atlas.log"
GX_VISIBLE_TEXT_ACCEPTANCE=1 cargo test --release --offline -p matplotlib-gx-core \
  --features gpu-text,test-hooks --test gx_surface_resident_frame_contract -- --nocapture \
  2>&1 | tee "$GX_TEXT_ACCEPTANCE_OUT/surface.log"
cargo test --release --offline -p matplotlib-gx-core --features gpu-text,experimental-depth,test-hooks \
  --test gx_resident_atlas_contract --test gx_resident_parameter_frames_contract \
  --test gx_resident_rotation_contract --test gx_surface_resident_frame_contract -- --nocapture \
  2>&1 | tee "$GX_TEXT_ACCEPTANCE_OUT/regression.log"
```

原始数据落在本地 Git-ignored `output/text-core-acceptance/`，含 `surface-resident.csv`、日志和 Atlas PPM（`atlas-before.ppm`、`atlas-mixed.ppm`、`atlas-grown.ppm`、`atlas-fresh.ppm`、`atlas-bounded-recovered.ppm` 等）。可见窗口 opt-in 用例占用本次 Winit EventLoop；隐藏窗口合约另跑。
