# Fill / Image Spike 首轮审查

审查基准：HEAD `170cc75`。只读检查产品与候选源码、报告、任务书、原始 JSON，并重新运行两次交接 audit。未运行 Cargo 测试、GPU 或测速，未修改两位作者的实现，未触碰 Marker。

结论：两项均需返工，暂不接入产品。实验方向值得保留；现有材料不足以证明完整能力切片成立。下面的代码问题由静态调用路径确认，新增图像后果需要作者用针对性 GPU 回归验证。

## A：Fill

### P1：多 Artist 编码始终使用首个 Artist 的资源与 uniform

位置：`experiments/primitive-spikes/fill/src/candidate/encode.rs:83`、`:101`；`src/main.rs:1209` 附近。

`encode_frame` 在循环前只绑定一次传入 bind group。循环内既不绑定 `artist.resources.bind_group()`，也不切换对应 uniform offset。Shader 只有一个 `u`，draw 的 instance range 固定为 `0..1`。打包多份 uniform 不会自动让后续 draw 读到下一份。

后果：多 Artist 仍读取首个 Artist 的点与 uniform，颜色、位置、深度都无法按请求独立生效。每个 Artist 资源独立的生命周期测试不能证明最终多 Artist 出图正确。

返工：先建立正确的逐 Artist Indexed Draw 基准。明确 uniform 寻址与资源绑定；使用位置、形状、颜色均不同的三个 Artist，验证透明顺序、重排、Clip 与冷重建一致。批处理在正确基准之上选择，不能先省掉必要绑定。

### P1：透明顺序 reference 直接复制 candidate

位置：`src/main.rs:739–747`。

`render_alpha_scene` 将同一份 `image` 写为 reference 与 candidate，diff 也由 `diff_image(&image, &image)` 生成，然后写 PASS。这条证据只能证明文件写入，无法检出任何透明顺序或颜色错误。

返工：使用锁定 Agg 3.11.2 独立渲染或经过核验的逐采样参考；交换 Artist 顺序作为负例，应产生可检测差异。撤回旧 ordered-alpha PASS。

### P1：拓扑变化无法使展开顶点失效

位置：`src/candidate/resources.rs:257`、`:283`。

GPU 实际消费 CPU 按 indices 展开的点列表。展开工作只由 data revision 触发。保持 data revision、改变 topology revision 及索引顺序时，仅上传了 Shader 没有读取的 index buffer，实际绘图仍用旧展开点。报告列出的 topology-only 生命周期测试没有验证这条出图语义。

返工：优先恢复真正 Indexed Draw，并完成任务要求的 F2 对照；如保留展开臂，缓存键必须包含其全部依赖。不要维持一个完全不参与绘制的常驻 index buffer 来证明驻留索引能力。Storage buffer 在 vertex shader 中允许间接索引，删除 WGSL 中对此限制的错误解释；原故障先核查 ABI/binding，再谈驱动归因。

### P1：View 实验没有实际移动视图；性能编码端点混杂

位置：`src/main.rs:1145`、`:1218–1246`。

view workload 只递增 revision，没有改变坐标或传给 shader 的变换。当前 uniform 仅有 anchor/viewport/color/depth，点预先转换为 display 坐标，尚未证明实际 Pan/Zoom 下零点上传。

另外，run_frame 创建了没有颜色/深度附件的临时 render pass 来测 encode，编码后未提交；随后 draw_frame 再次执行真正编码与 uniform 上传。该探针与实际帧不等价，存在校验错误和重复工作风险。

返工：真实改变相机并检查图像位移、零几何上传；只记录真实业务帧各阶段，删除多余编码。按任务书区分 CPU prepare、encode/submit、完成延迟。补齐规定的 1/100/1000 × 4/32/256 规模；不可用 100 区域外推替代 1000 区域实测。F0/F1 按同一合法带状输入比较，通用多边形另列。

### 交接与架构

当前 audit 为 INCOMPLETE：`agg_reference.py`、`src/driver/agg.rs`、`src/main.rs` 三份源码哈希失配；report 的 handoff 哈希也失配。必须在源码稳定后重跑受影响验证，重新生成 manifest；不能仅重签哈希冒充旧运行对应当前源码。

`src/main.rs` 超过 1200 行，应按 correctness / lifecycle / benchmark / evidence 拆分。候选 prepare 立即发布 resident revision，尚无任务要求的 Pending → Submit/Commit → Retirement 闭环；集成前补齐 Abort/Retry，不能直接搬入产品。

可保留成果：Earcut/Lyon 来源调查、基础单多边形图像、带状模板、Typed Reject 和部分资源复用实现。报告中 13→6.2 ms 仅作为待重新验证的 prepare 实验，不能用来批准多 Artist 产品路径。

## C：Image

### P1：CPU RGBA 基准在 Style 更新时保留旧颜色

位置：`experiments/primitive-spikes/image/src/candidate/prepare.rs:230–247`。

set_style 标记 style_dirty 后，prepare 只重写 LUT。DataPath::Rgba8Cpu 的纹理已保存映射后的 RGBA，Shader DIRECT 分支不读取 LUT；dirty 为空时，没有重映射原像素。因此 LUT/norm 改变后，I0 与 I1 不再计算同一个结果。

返工：CPU RGBA 路径的 norm/LUT 变化必须重映射权威源数据；GPU Scalar 路径只更新 LUT/参数。增加 Style A→B→A 出图对照，然后重跑 style 性能。撤回“两臂 style 均零矩阵上传且等价”的结论。

### P1：Under 判定晚于整数截断，与官方语义不同

位置：`src/candidate/colors.rs:148`；`src/candidate/image.wgsl:92`。

候选先 trunc 再判断负值。以 bins=8、归一化值 t=-0.01 为例，-0.08 截断成 0，误落入第一个普通颜色。官方本地 `.venv-baseline/Lib/site-packages/matplotlib/colors.py:829` 在转整数前计算 `mask_under = xa < 0`。

此外 CPU scale1 对 Inf 不执行 clip，GPU 在 clip 开启时执行 clamp，两臂边界行为不一致。

返工：对照锁定官方版本，固定 Under/Over/Bad、NaN/Inf、clip 和退化 norm 的处理顺序，补 bin 端点两侧与小幅负值回归。当前小场景无差异不能证明完整 Normalize 兼容。

### P1：Bilinear 缺少正确参考，任意 quad 寻址仍依赖全屏

位置：`src/candidate/pipeline.rs::build_params`；`src/candidate/image.wgsl::scalar_texel_lerp` 与 RGBA_LERP 分支。

data_scale 以完整 NDC [-1,1] 为依据，没有根据 quad_ndc 的实际子区域求逆映射；子区域 quad 会采到错误图像范围。Bilinear 使用当前 uv 的 floor/mix，需核验以 texel center 为原点的半像素关系。目前只与 Nearest 参考比较，无法裁决 Bilinear 正确性。

返工：分别建立 ScalarBilinearPreCmap / RgbaBilinearPostCmap 的独立同语义 CPU 参考；验证 1:1 像素中心、非整数缩放、非全屏 quad、反向 extent 与 NaN 邻域。未经验证的模式先明确标为 experimental，不能写为已支持。

### 交接、生命周期与性能范围

当前 audit 为 INCOMPLETE，唯一哈希问题是 `tmp/primitive-spikes/c/progress.md`；源码清单逐文件哈希当前一致。锁定最终交接后修正记录，并将实际未完成项列为未完成。

官方出图使用 3.10.8，未达到任务锁定 3.11.2 的外部基线要求；源码核验不替代实际版本对照。Bilinear、Clip、Abort/Retry、删除复用、提交前后资源状态等仍缺充分证据。prepare 里立即替换 resident 并清 first_prepare/style_dirty，不具备产品提交事务；staging encoder 被丢弃后的重试需单独验证。

当前 I0 接收 scalar 再映射成 RGBA，不能代替“用户直接输入 RGBA8 图像”的 API 验证。f64 图像锚点也需与标量 dtype 区分，拒绝 f64 标量不能覆盖空间坐标精度问题。

4096² 全更新 242.6→47.5 ms 是报告中的 CPU prepare+encode 对比，排除了 GPU 完成；可作为方向线索，待正确性和基线修复后重新验证。不能表述成整帧 5.1× 加速。

可保留成果：R32Float 驻留、GPU LUT、独立 LUT 生命周期、Dirty Rect 与两种上传 API 的调研。产品 TextureOperation 扩展仍由唯一集成人负责。

## 收口顺序

1. A/C 各自在原 owner 目录修复上述正确性与独立 reference。
2. 补针对性生命周期与同语义 A/B，重新产生受影响的图像及性能证据；任务书已授权相关测试。
3. 源码冻结后运行 audit，记录真实 exit code 与未完成项。audit 通过仅代表交接可审查。
4. 主审再次复核后确定产品接入；本轮不合入、不删旧基准、不清理他人工作。
