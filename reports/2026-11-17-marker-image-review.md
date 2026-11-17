# B Marker / C Image 交接审查

后续更新：C 两项定向收口已完成，状态以 [Image 复审](2026-11-17-image-re-review.md)
为准；下文保留首轮发现。B 的返工项仍独立有效。

范围：读取最新源码、任务书、交接和原始 JSON，重新执行两个只读 audit。
未运行测试、GPU、benchmark；未改动 B/C 实现或产品代码。

## 结论

- B：REQUEST_CHANGES，百万点正确性与动态负载结论不能接受。
- C：上轮三个主要修复有对应代码及证据，Nearest/Scalar/LUT 基础成果可保留；
  任意缩放和原始 RGBA 输入校验仍需定向收口，暂不原样接入产品。
- 两人均有可复用成果，无需推翻算法。先闭合具体正确性，再按产品共享事务接入，
  不再以长时间重复完整测速代替定位。

## 自检与来源

| 角色 | 实际 manifest | 当前结果 |
|---|---|---|
| B | output/marker-handoff-final/handoff.json | READY_FOR_REVIEW |
| C | output/2026-11-16-primitive-spike-image/handoff.json | READY_FOR_REVIEW |

B 指纹 `11bba71c41ba47f41711ebd90478df7df8a7c69ee53a06ec1e964f9734accebc`。
C 指纹 `05e29de1a855fd5fc835db5ac3ab2e89f2c6685f6d0e83c3d3b047a2e1500d2d`。
B 报告开头还指向 marker-handoff，应改为最终目录。audit 检查哈希与交接完整性，
不证明几何、工作负载及计时端点正确。

## B：必须修复

### P1：百万点的深度 rank 被逐点耗尽

证据：

- `experiments/primitive-spikes/marker/src/main.rs:423`：
  `ranks.push(rank_base + index as u32)`。
- `candidate/streams.rs:248` 将每点 rank 写入 descriptor。
- `candidate/marker.wgsl:130`：`depth = 1 - (instance.rank + 1) / 65536`。
  mesh 与 vertex-buffer shader 使用同类公式。
- `candidate/pipeline.rs:280`：unclipped_depth=false；depth compare Less、write=true。

当 rank_base=0 时，index 65536 开始深度为负；一百万点中后续 934464 个实例
进入近裁剪面外。提交百万个 instance 不证明绘制百万个 Marker。当前大规模
性能不能代表完整可见点集，必须撤回该解释。

报告同时称 Collection 内所有 Marker 共用 rank，与实际逐点编码相矛盾。
不能只将 rank 改为 Collection 常量并继续使用 Less：同平面后绘制的 Marker
会被前面的深度写入拒绝，透明重叠语义仍错。

正确的接入方向是分开 Collection 的全局排序与 Collection 内的实例顺序。
Marker 是独立图形，必须按原实例顺序累积透明混合，不套 Stroke 自交去重。
可调查独立 Marker pipeline 的同 Collection rank + LessEqual，或保持画家顺序
并关闭 Marker depth write；两种都是待定向验证的 render state 选择，不能直接
替换全局 Stroke 的 Less 契约。

最小验证：65535/65536/65537 及百万点尾部的独立可见哨兵；相同位置、不同颜色
的两个半透明实例；Collection 前后插入 Stroke / Fill。检查实际像素和顺序，
不能只看 draw instance_count。小场景通过后才跑一个百万点筛选。

### P1：View / Style / Data 测速只改 revision，没有改对应输入

`src/main.rs:2022–2041` 中：

- view_revision 增加，但没有传给 GPU，也没有改变不可变的 `view`。
- Style 增加 color_revision，descriptor 仍由原 Collection.style/colors 生成。
- Data 增加 position_revision，descriptor 仍由原 Collection.display 生成。
- `uniform` 由原 collection 和原 view 计算，因此 View uniform 上传为 0。

这能测重复打包和重传同一份数据的成本，无法证明真实平移、换色或位置动画。
“百万点 View ≤0.2 ms / met”应撤回，先重命名为未变化输入的缓存检查。

修复负载本身：相机真实变化、颜色真实切换、位置实际移动；每类至少保存 A/B
两帧并与冷重建核对。使用权威 f64 数据与固定输入哈希，使两臂处理同一变化。
验证实例数量、实际可见哨兵、上传字节、位置/颜色差异共同成立。

### 证据和接入边界

1. `large-offset` 的参考与候选均为 0 前景，点 [1e6,-1e6] 直接在当前视口外。
   这条用例无法证明 anchor 精度。改成大偏移数据配相应相机，Marker 位于视口内，
   与平移到局部原点的参考比较。subpixel 的两侧 0 前景也不能证明小点可见性。
2. 官方基线实际为 3.10.8，需切换现成 `.venv-baseline` 的 3.11.2。
3. 报告 static 表称百万点 prepare 19–45 ms，而最终 1M-uniform-small.json 的
   candidate_static_prepare_p50_ns=1300。不要把不同负载、配置和端点混成同一表。
4. Per-point Color 更新仍上传 64B 全 descriptor；SoA 只有打包单测，未接 GPU。
   当前只能称原型，不能宣称 position/color streams 的独立上传已经闭环。
5. `InstanceResources::prepare` 立即 Queue 写入并发布 resident。Abort/Retry 的
   “相同版本零上传”不能替代产品 Pending/Submit/Commit 事务。
6. main.rs 2203 行，需按 correctness / lifecycle / benchmark / evidence 拆分。
   保留形状公式、来源与有用的 shader 实验，不直接应用 integration.patch。

## C：已确认的修复

- CPU RGBA arm 在 norm/LUT 变化后强制重新映射，新增 A→B→A 出图证据。
- Under/Over 先判浮点范围再转整数，补小负值与 Inf clip。
- 支持用户直接输入 premultiplied RGBA8 的独立入口。
- 子 quad 反解和 Bilinear texel-centre 已调整，Bilinear 明确标 experimental。
- 官方 Agg 运行版本已锁定 3.11.2；17 行证据为 11 hard / 4 negative / 2 experimental。
- Lifecycle 增加 staging abandoned/retry 像素对照与删除复用。

这些比上一轮完整。C 报告如实保留预算未达、Bilinear 未完整验证及产品事务缺口。

## C：剩余收口

### P1：RGBA8 输入入口遗漏通用零尺寸检查

`candidate/prepare.rs::prepare_rgba8` 仅调用 `validate_rgba8`，后者检查 norm、
alpha 和 pixels.len；没有 scalar 路径 `validate()` 中的 dims 非零检查。
`dims=(0,0), pixels=[]` 会通过长度校验并进入 Texture 创建，应在设备调用前
返回 EmptyData。尺寸零、长度溢出、非法 target/quad 等几何契约应由两种输入
共同调用的布局校验承担，避免每个入口补一份条件。

### P1 / 必须核验：Nearest 的非整数缩放像素中心

`candidate/pipeline.rs:150–152` 给 Nearest/Direct 减去 half_fx/half_fy；
`reference.rs:34–45` 使用 floor(px*cols/target_width)，GPU 与本地参考共享同一
角点采样规则。整倍数放大恰好常常与像素中心采样落在同一个 texel，当前 Agg
小图证据不能裁决非整数情况。

已读本地官方来源：`../matplotlib/extern/agg24-svn/include/agg_span_image_filter.h`
初始化 filter offset 为 0.5；`agg_span_image_filter_rgba.h:59–68` 在目标像素
中心插值后取整数 texel。按这个中心规则，横向 3→5 的期望索引为
[0,0,1,2,2]，当前角点规则为 [0,0,1,1,2]。

这是静态定位的具体反例，尚未在本轮启动 Agg/GPU 实测。下一步固定三色、透明度
全 1 的 3→5 / 5→3 / 7→11 图片，锁定官方实际输出后裁决，检查 Upper/Lower、
反向 extent 与局部 quad；不能再用与候选同公式的参考证明外部兼容。

### 接入时必须保持的限制

1. `TexelMode::of` 对两种 RGBA path 均无条件 Direct；请求 Bilinear 时仍取
   Nearest。产品首版要显式拒绝这些未支持组合，不能静默降级。
2. RGBA Bilinear 的透明桶仍有 96 像素差，合成白底后最大残差 63；作为已披露
   experimental 保留，不能用“不透明像素一致”宣告完整模式正确。
3. `prepare_inner` 仍立即替换 resident、写 Queue uniform、清 style_dirty。
   commit_staging 只保护部分矩阵上传。产品需要统一 frame token、纹理/绑定
   generation、提交后发布及中止恢复；不原样迁移其私有生命周期。
4. integration-needs 声称纹理必须采用与 Buffer 相反的 Abort 政策，论据不足。
   可选新纹理 generation、完整权威数据恢复或可丢弃暂存；必须按产品统一事务
   验证。不要因此另起 Queue、上传池或删除现有 Buffer Recovery。
5. 4096² 的 230.5→39.7 ms 是 CPU prepare+encode；不能表述为整帧 5.81×。
   Style 0.249 ms 未达 0.1 ms，报告保持这个结论。

## 后续工作应缩小范围

B 先修 rank、真实动态输入与可见大偏移，再用少数决定性场景验证，暂停重复
整套大规模矩阵。C 先补通用 RGBA 校验和非整数 Nearest 独立参考，两项均为
明确收口；Bilinear 暂不扩展。

正确性修复后的新证据与源码重新绑定。旧性能保留为历史，不把旧哈希重签成新
验证；只有影响性能结论的改动才重跑对应 benchmark。产品调度接入由唯一集成人
负责，沿用 Fill 已建立的 FrameUploads / Ordered Scene / Submit 生命周期。
