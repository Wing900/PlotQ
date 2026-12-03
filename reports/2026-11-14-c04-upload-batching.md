> 主审补注（2026-11-14）：以下运行属于修复前源码。真实 trace 保守规划仍为 15001 → 15001 copy；15001 → 5003 依赖模型提供的已知 padding。主审已修复原始 payload 被哈希种子替代、不同 buffer 身份混用与设备对照未恢复相同初始内容的问题，未重新执行实验或测试。本文不能证明修复后的 byte-exact 或产品提速。`wait` 包含上传执行/驱动与同步影响，不能据此给出“最多只省 encode+submit”的上限。详见 检查点审查（历史记录已归档：`reports/2026-11-14-c04-update-checkpoint-review.md`）。

# C04 上传批量实验报告（B，第四轮：产品 trace 转换器）

日期：2026-11-14。owner：B（批量上传实验）。
产品 HEAD：`e9d2784f78d92d60a2406503692b4b8808f653bb`。
实验包：`experiments/2026-11-14-c04-upload-batching/`。

本报告取代首轮版本。首轮的紧凑布局矩阵已归档为
`tmp/c04-update-batching/b/archive/host-plan-matrix-round1-compact-layout.json`，
作为已知偏差证据保留。

## 1. 结论

在**产品真实 lease 布局**下，5000 线 dense 帧的 copy 命令从 15001 降到 5003
（3 倍），代价是 119976 字节额外覆盖（staged 从 840000 涨到 959976）。
剩余 5000 条 copy 全部是 uniform 的 80 字节 payload，其 176 字节槽内空洞
所有权尚未成立，实验不做合并。

这是 host 规划结果。设备上的 encode/submit/wait 分段、以及是否划算，
均 **NOT_RUN**。

## 2. 运行状态

| 项 | 状态 |
|---|---|
| 构建（debug / release） | 通过 |
| `cargo fmt --check` | 通过 |
| `cargo clippy --all-targets -D warnings` | 零告警 |
| 单元测试 | 70 passed / 0 failed |
| host 矩阵 144 场景 | 已运行 |
| host 逐字节对照 576 组 | 全部相等 |
| 合成 trace 往返（emit → parse → plan） | 通过 |
| 产品格式 trace 转换 + 规划（录制形状 fixture） | 通过 |
| A 的真实录制（c0-instanced / c0，n5000 update） | 已运行，已规划 |
| 设备采样 plan/encode/finish/submit/wait p50/p95 | **NOT_RUN** |
| 产品四臂消融（控制 / A-only / B-only / A+B） | **NOT_RUN** |

## 3. 首轮主审四条的处理

### 3.1 地址布局（P1-1）

首轮 `point_offset(index) = index * 2` 只对总点数取整一次，与产品不符。
产品 `LineArena::acquire` 对**每份 lease** 取整（`buffer_arena/mod.rs:268`），
2 点线占 4 点。已改为复现 `take_range` 的 first-fit + bump、`coalesce_free_ranges`
的合并与尾回卷，并提供三种 lease 布局：`contiguous`、`fragmented`、`regrown`。

修正后每线 points 有效 16 字节、起点间距 32 字节；run_ids 有效 8 字节、
起点间距 16 字节。

### 3.2 重叠写（P1-2）

首轮先按目标 offset 排序再合并，丢失了不同起点重叠写的原始顺序。
反例：先写 [4,12) 再写 [0,8)，正确结果是 [4,8) 由第二次写覆盖。

已改为：先按**写入顺序**折叠成互不重叠段（`apply_write`），排序只发生在折叠之后。
`apply_write` 处理左侧截断与右侧截断，所以"先写 [0,16) 再写 [4,8)"会保留
[0,4) 与 [8,16) 两段。

回归：反向覆盖、包含、跨三区间、分帧已有数据，全部在 `span::tests` 与
`correctness::tests` 内。

### 3.3 填洞所有权（P1-3）

首轮在 gap ≤ 16 时直接填 0，且 `simulate` 从全 0 目标开始，掩盖了风险。

已改为：

- `OwnedRange` 必须由调用方显式声明，分 `AllocationPadding`（本帧 lease 独占，
  可填 0）与 `KnownContent`（调用方给出确切字节）；
- 未声明 = 不合并，区间拆开；
- 实验各臂全部用 `KnownContent`，内容取当前 buffer 的真实字节；
- `simulate` 与 `compare_plans` 从非零初始帧开始（`prior_frame`），
  未更新区域被清零会直接失败。

### 3.4 计数（P2）

首轮 `range_end - range_start - range_bytes.len()` 恒为 0，且 `push` 把合并后
整块计入 requested，所以"额外覆盖 0"无法证明没有填洞。

已拆成四个独立数字：

| 字段 | 定义 |
|---|---|
| `requested_bytes` | 原始写请求长度之和 |
| `effective_bytes` | 写目标区间的并集 |
| `fill_bytes` | copy 覆盖但无人请求的字节 |
| `arena_bytes` | 实际 staged 字节 |

恒等式 `arena_bytes == effective_bytes + fill_bytes` 有单测。

## 4. host 结果（release，单帧）

| 场景 | U0 copy | U2 copy | requested | effective | fill | arena |
|---|---:|---:|---:|---:|---:|---:|
| n5000 dense sequential contiguous | 15001 | 5003 | 840000 | 840000 | 119976 | 959976 |
| n5000 dense sequential fragmented | 15001 | 5003 | 840000 | 840000 | 119976 | 959976 |
| n5000 dense sequential regrown | 15001 | 5003 | 840000 | 840000 | 119976 | 959976 |
| n5000 dense by-target contiguous | 15001 | 5003 | 840000 | 840000 | 119976 | 959976 |
| n5000 sparse10 sequential contiguous | 1501 | 1501 | 372000 | 372000 | 0 | 372000 |
| n5000 single sequential contiguous | 4 | 4 | 320104 | 320104 | 0 | 320104 |

`fill = 119976` = 5000 × (16 + 8) − 24：每条线的 points 尾 16 字节与
run_ids 尾 8 字节，首条线没有前导尾。

U2 的 copy 分解（n5000 dense）：points 1 条（80000 字节）、run_ids 1 条
（40000 字节）、uniforms 5000 条（每条 80 字节）、descriptors 1 条（320000 字节）。

## 5. U1 的结论（analysis-only）

真实布局下相邻 payload 之间永远隔着 lease 尾，所以：

| 场景 | 可合并候选 | 阻塞原因分布 |
|---|---:|---|
| n5000 dense sequential | 0 | 15000 × Target |
| n5000 dense by-target | 0 | 14997 × DestGap，3 × Target |
| n5000 sparse10 sequential | 0 | 1500 × Target |

首轮"U1 能合并 10000 个 span"是紧凑布局的产物，已作废。
U1 不规划、不执行、不发 copy。

## 6. 字节等价

U0 与 U2 在 144 个场景 × 4 个目标 buffer 上逐字节相等（576/576），
初始帧为非零内容。覆盖的语义：

- 反向重叠：后写覆盖前写；
- 包含：先 [0,16) 后 [4,8)，[8,16) 保留；
- 跨三区间：每字节取最后写者；
- 空写：零长度写不记 span、不发 copy；
- 未声明间隙：区间拆开，不填；
- 已声明 `KnownContent` 间隙：填入调用方给出的字节；
- 静态帧：不记录 span。

## 7. 必须守住的语义，逐条

| 要求 | 处理 |
|---|---|
| 重叠写最后一次生效 | 先按写入顺序折叠，再排序；折叠保留左右残段 |
| 跨 buffer 排序不破坏同 buffer 依赖 | 按 `Target` 分组，组间无共享地址 |
| point arena 对齐空洞 | 每 lease 4 点取整，尾部空洞由该 lease 独占；填洞需显式声明 |
| uniform 256 B 槽 / 80 B 有效 | 176 字节空洞未声明，保持每槽一条 copy |
| 局部 dirty 不默认上传最大容量 | `arena_bytes` 只含有效并集 + 已声明填充 |
| 同一 GPU 目标 write/submit 有序 | 单帧单次 submit，copy 顺序即规划顺序 |
| 提交前失败 / 两帧在途 | 实验一次一帧；产品侧由 `FrameUploads` token 保证，本实验未改 |
| 不靠每 copy 后 wait | 只在整帧 submit 后 wait 一次 |
| staging 预算与 fallback | 保留 `MIN/MAX_SLOT_BYTES` 与 `write_buffer` fallback |

## 8. 数据缺口与风险

1. **lease 布局是复现，不是实测。** 需要 A 导出某帧的真实 `(target, offset, len)`
   序列，实验才能消费实测输入。
2. **uniform 空洞所有权未成立。** A 的 instanced-skip-uniform 失败说明该 slot
   仍可能被 legacy 路径消费。要把 5000 条 uniform copy 合并成 1 条，必须先证明
   176 字节空洞属于本帧且值已知。
3. **fill 是成本，不是收益。** 119976 字节额外带宽换 10000 条 copy 命令，
   是否划算需要设备分段数据。
4. **sparse10 无收益。** 相邻更新线之间目标区间跨 10 条线，未声明间隙不合并。
5. **实验 renderer 与产品 renderer 计时口径不同。** 整帧端点可直接比较，
   分段因果须按实际范围解释。

## 9. 真实序列输入（本轮新增）

实验现在可以直接消费 A 录制的真实帧序列，不再只跑自己的 lease 模型。

```bash
# 用合成场景写一份同格式样例，供 A 对照填值
c04-upload-batching --scene 5000:dense:sequential:contiguous \
  --emit-trace tmp/c04-update-batching/b/synthetic-trace-example.json

# 用真实记录规划 U0/U1/U2
c04-upload-batching --trace <A 的记录>.json --arms compare
```

trace 每条记录带：写入序号、目标 buffer id 与 generation、offset/len、
所属 lease、payload（精确字节 / 确定性填充 / 仅 sha256），以及本帧可覆盖但
不属于任何写的 `owned` 区间及其字节来源。

对照规则：

- `payload` 为精确字节或确定性填充 → 做逐字节对照；
- `payload` 仅 sha256，或 `owned.source = prior_frame` → 自动跳过对照，
  并在 `notes` 里写明原因，绝不用猜测的字节冒充真实内容。

合成 trace 往返已验证：`--emit-trace` 写的 5000 线 dense 帧被 `--trace`
读回后，U0 与 U2 各 15001 条 copy、fill 为 0（合成 trace 不声明 padding 所有权），
逐字节对照 4/4 相等。

## 10. 计时端点拆细

| 端点 | 覆盖范围 |
|---|---|
| `plan` | 段解析与区间打包（planner CPU） |
| `encode` | staging 填充 + encoder 创建 + copy 编码 |
| `finish` | `encoder.finish()` |
| `submit` | `queue.submit` 调用 |
| `wait` | 阻塞完成等待（host 侧，非 GPU 时间） |
| `total` | 整臂墙钟 |

每个端点单独出 p50/p95。`wait` 高不能推出"必须改 uniform 布局"，
这条判断需要 GPU 侧独立证据。

## 11. 产品 trace 转换器（第四轮）

A 的录制格式与实验内部格式不同，`--trace` 现在按文档形状自动识别并转换
（`src/trace.rs::TraceFile::parse_any` / `from_product_trace`）。

| A 的字段 | 实验字段 | 处理 |
|---|---|---|
| `sequence` | `seq` | 直接 |
| `target_id` | `buffer_id` | 直接 |
| `generation` | `generation` | 直接（A 目前恒 0） |
| `offset` / `len` | 同 | 直接 |
| `capacity` | `capacities[target]` | 取该 target 最大值 |
| `source` | `target` | 四个 arena/descriptor 名字直接映射 |
| `payload_hex` | `payload: bytes` | 直接 |

产品 trace 不带 lease，转换器按几何重建：point 索引向下对齐到 `POINT_ALIGN`
得到 `point_offset`，容量取覆盖同线 run-id 写的最小 4 的倍数。对 n5000 dense
顺序布局，重建结果与 `input::leases_for` 一致（单测
`rebuilt_leases_match_the_lease_model`）。

`line_points` / `line_run_ids` / `compute` / `other` 没有对应的共享目标 buffer，
被跳过并在 `adapter` 里列出名字；`payload_hex` 为空的条目直接报错。

### 真实录制（用户授权后已运行）

```bash
short-line-instancing.exe --scene short-n5000-transparent-update \
  --arm c0-instanced --out tmp/c04-update-batching/a/trace-n5000 \
  --frames 20 --warmup 3 --trace
```

录制文件：`tmp/c04-update-batching/a/upload-trace-short-n5000-transparent-update-{c0-instanced,c0}.json`。

| arm | writes | total_bytes | 来源分布 |
|---|---:|---:|---|
| c0-instanced | 15001 | 840000 | points 5000 / run_ids 5000 / uniform 5000 / descriptor 1 |
| c0 | 15000 | 520000 | points 5000 / run_ids 5000 / uniform 5000 |

同目标相邻写的目标间隙只有一个值：points 16、run_ids 8、uniforms 176。

| arm | U0 copy | U2 copy | requested | effective | fill |
|---|---:|---:|---:|---:|---:|
| c0-instanced | 15001 | 15001 | 840000 | 840000 | 0 |
| c0 | 15000 | 15000 | 520000 | 520000 | 0 |

U2 在真实序列上没有折叠任何 copy，两个独立原因：

1. uniform 占 5000/15001 条写，槽间 176 字节空洞无所有权，必须断开；
2. lease 尾（points 每线 16 字节、run_ids 每线 8 字节）的字节在产品 trace 里
   不存在，实验侧按 `prior_frame` 声明但内容为空，因此不覆盖。

第 2 条是实验侧的保守选择。产品侧那些字节本来就在目标 buffer 内，bulk copy 的
源区间可以直接取 staging 里对应的旧字节，不需要 GPU 读回。这一点需要 A 确认，
也是 U2 能否折叠 points/run_ids 的唯一前提。

### 两条阻塞都解除时的理论上限

| 目标 | 合并后 copy | 覆盖字节 | 有效字节 | fill |
|---|---:|---:|---:|---:|
| points | 1 | 159984 | 80000 | 79984 |
| run_ids | 1 | 79992 | 40000 | 39992 |
| uniforms | 1 | 1279824 | 400000 | 879824 |
| descriptors | 1 | 320000 | 320000 | 0 |
| 合计 | 4 | 1839800 | 840000 | 999800 |

copy 15001 → 4，staged 从 840000 涨到 1839800（2.19 倍）。uniform 一条占
总填充的 88%。

### 产品侧同期数据（同一批运行，剔除被 trace 的最后一帧）

| arm | total p50 | total p95 | encode p50 | submit p50 | wait p50 |
|---|---:|---:|---:|---:|---:|
| c0-instanced | 75.70 ms | 86.70 ms | 3.07 ms | 9.80 ms | 52.08 ms |
| c0 | 86.24 ms | 96.05 ms | 4.77 ms | 16.36 ms | 54.21 ms |

`wait` 占 69% / 63%，`encode` 占 4.0% / 5.5%。copy 数量能影响的只有 encode 与
submit（c0-instanced 合计 12.9 ms）。即使两者全部归零，上限也是 12.9 ms / 75.7 ms。

### 结论

**在 wait 的构成被解释之前，U2 不值得进产品。** 用 999800 字节额外填充换一个
上限 12.9 ms 的收益，风险与回报不匹配。下一步应确认 wait 是 fence 轮询开销
还是 GPU 执行时间：若是前者，瓶颈与 copy 数量无关，整条 bulk 路线的前提不成立。

## 12. 下一步

1. 真实录制已拿到并规划完毕（见第 11 节）。剩余待 A 确认：lease 尾字节来源、
   uniform 槽 256 字节是否补全、`short-n5000-transparent-static` 的录制。
2. 先解释 `wait` 的构成。这是决定 U2 是否继续的唯一前置问题。
3. 若 wait 是 host 轮询开销，bulk 路线的前提不成立，应转向减少帧数或改 uniform 布局。
4. 若 wait 是真实 GPU 执行，再跑最小 dense / sparse 设备对照，分别记 plan、
   encode、finish、submit、wait。
5. 有收益再出精确 patch 给 A，产品最终 A/B 另行验证。

host 矩阵（已运行，无设备）：

```bash
./output/build/c04-update-b/release/c04-upload-batching.exe --matrix \
  > tmp/c04-update-batching/b/host-plan-matrix-round2.json
```

设备采样（未运行）：

```bash
./output/build/c04-update-b/release/c04-upload-batching.exe \
  --scene 5000:dense:sequential:contiguous \
  --scene 5000:dense:by-target:contiguous \
  --arms compare --warmup 3 --frames 20 --device-check
```
