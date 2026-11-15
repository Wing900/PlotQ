# 2026-11-15：E6 增量缓存与 C04 接入交接

本轮开始于11月14日晚，结束于11月15日凌晨；原始输出沿用开始日目录 `output/2026-11-14/e6-night-final/`。

## 已完成的工程工作

1. `renderer/identities.rs` 负责请求顺序与资源句柄缓存；逐项比对 LineId，用 store epoch/slot generation 校验句柄，稳定场景的 prepare 哈希查询从5000次降到0。删除、复用、clear、请求重排会重新解析需要的项。CPU 存储顺序不承担 painter order。
2. `resources/short_cache.rs` 仅保存 CPU 派生编码，以 data Revision 为键；每次 view 变化仍执行共享精度检查。数据连续变化时直接消费本帧编码，避免每帧保存无用 CPU 缓存；Revision 稳定后建立可复用缓存。
3. GPU 点驻留仍由 source Revision、真实 lease 及 allocation generation 判断；CPU 编码缓存不代表 GPU 已提交。既有 FrameUploads 重发/提交协议保持不变。
4. 静态帧重复观察得到 `scans=0 / point_upload_bytes=0 / line_lookups=0`；固定5000条静态短线热帧 draw=1、copy=0、descriptor上传=0。
5. PointShadow 新增 Pending 状态：重建后未恢复的 live payload 阻止跨区间合并；明确写入 payload 后才将其余 lease 范围视为 padding。merge模式切换会使点驻留失效，避免未完成 prepare 的 shadow 数据被丢弃后误报 GPU 已更新。
6. 新增资源专项标准 `acceptance/standards/c04-shared-resources-v1.json`，接入已有统一 `cargo accept resources` 入口；没有新增平行验收器。

## 五轮配对结果

每个负载都是5000条透明短线、640×480、100 DPI、MSAA4；Intel Iris Xe / DX12。每轮60帧预热、200帧采样，AB/BA交替。控制二进制是上一轮已验证的 `e6-root-close/candidate.exe`。

时间端点：模型更新 → prepare → encode → submit → 等待该提交完成；不含像素读回。表中时间为五轮各自 p50 的中位数，单位ms；比值为逐轮比值的中位数，二者计算方式不同。

| 场景 | prepare p50 | 完整帧 p50 | prepare比值 | 完整帧p95比值 |
|---|---:|---:|---:|---:|
| 全量端点更新 | 2.039 → 2.043 | 4.117 → 4.128 | 1.002 | 0.910 |
| 静态 | 1.978 → 1.676 | 3.454 → 2.958 | 0.868 | 0.814 |
| 10%端点更新 | 2.018 → 1.723 | 3.872 → 3.341 | 0.857 | 1.001 |
| 1%端点更新 | 1.990 → 1.683 | 3.780 → 3.253 | 0.846 | 0.823 |

全量更新的 prepare 没有稳定改善（2/5轮改善），不宣称全量更新再次加速。静态 prepare 4/5轮改善，10%和1%更新均5/5轮改善；尾部仍有波动。1 ms prepare、2 ms完整帧目标尚未达到，E6总体不得标PASS。

候选逻辑 point payload：全量80000 B、10%更新8000 B、1%更新800 B、静态0 B。稀疏 dirty 窗口可能合并并重传未变化的已知 payload/padding，因此逻辑 payload 降幅不等于实际总线字节降幅。

第一版缓存出现全量更新约7%的 prepare 退化，输出保留在 `e6-night-close/`。随后消除了无效 CPU 缓存写入和 pending判断前的大结构复制，最终全量更新回到近似持平。未删除失败结果、慢帧或择优拼接轮次。

## 当前源码验证

- 控制/候选17场景各3个状态，RGBA SHA **51/51一致**，A→B→A确定性成立。
- 混合路由12组、每组depth→composite→depth-return，**36/36逐字节一致**；覆盖短线、多点折线、Round、NaN/退化、请求重排、remove/recreate、clear、merge切换、4096点容量增长。
- 稀疏更新跨未修改对象：与全新renderer参考逐字节一致。
- 后段精度检查失败 → merge模式切换 → 重试：与全新renderer参考逐字节一致。
- 上述合计 **38个路由图像比较**，均检查非空；另有静态缓存零扫描/零点上传/零lookup机制断言。
- 核心 default check、gpu/all-features 两组 all-targets严格clippy、资源探针严格clippy、fmt与workspace build通过。all-targets只编译测试，本轮未执行cargo test/pytest。
- 未运行Surface真实窗口、窗口resize、device-lost恢复，也未重跑官方Agg图集或全仓正式测试；不能继承旧源码的测试PASS。

## 统一资源入口

```text
cargo accept resources --standard acceptance/standards/c04-shared-resources-v1.json --output output/<NEW-run> --execute
```

最终资源专项实际执行：2条曲线、2条线（含1条dash）、6轮churn、7类必需场景均有记录，稳态0 buffer/0 upload，移除后0 resident。结果 **REVIEW_REQUIRED / exit 2**，仅剩profile的两项内存预算为null；原始结果和可复算封条位于 `e6-night-final/resources/`。

首次运行在 `e6-night-close/resources/` 报FAIL：探针依赖默认storage，产品默认SharedArena使cold/grow阶段没有逐线buffer分配，违反探针既有PerLine不变量。修复只将该探针显式锁定PerLine，没有放宽gate或改产品默认。独立arena/depth生命周期由上述图像探针补充，不能把PerLine资源结果当作arena资源预算通过。

本profile只验共享核心资源，不覆盖完整C04图像和性能；不得替代C04全部闸门。

## C04收口判定

**C04 integration-ready / REVIEW_REQUIRED，尚未 accepted。**

- 工程交接：consumer区分、batch-only保护、缓存失效、shadow恢复与切换重试已有源码和定向证据；共享资源入口从缺配置补为可执行。
- F1剩余专项：真实窗口resize与低层未提交encoder/在途资源退休专项尚未在本源码上重跑。
- F2剩余：C04完整图像Baseline/阈值与性能、内存预算仍待既有流程审核；还不能把多个独立结果自动拼成统一C04 PASS。
- F3：接入文档、支持范围、命令和原始证据已整理；没有commit/push，未提交内容需在审核后形成Git检查点。

横向开发可从设备无关的C05和隔离的C06推进；共享render集成保持唯一写入者。后续性能专项不继续无限塞入C04既定能力范围。

## 证据

- `output/2026-11-14/e6-night-final/summary.json`：20对负载/轮次记录、51个状态、38个路由、资源结果、exe SHA。
- 控制SHA：`582a77f425799d303f3dda1ecf0617726de2e2733857682bbd130aba50b533ce`。
- 候选SHA：`a6f4e9c0955a104e6ae60ddc2748baeb7852341266d6c89d49febb9787518ebe`。
- `candidate-source-manifest.json`与`source-stability.json`：最终采样核心/实验源码未变；采样持有仓库GPU锁，结束后释放。
- `commands.json`、`validation.log`、`static-cache-and-lifecycle.log`：复现命令与机制断言。
- 开工快照在 `e6-night-close/before.zip`；本轮差异在 `e6-night-final/night-only.patch`。新增模块直接保存在工作区，不依赖临时patch恢复。
- 执行脚本 `tmp/e6-night-close/run_final.py` 使用固定输出路径，复跑应改NEW目录，保留原证据。

明早接入按 `docx/19-c04-integration-handoff.md` 执行，暂不重开E4/FrameGraph/多线程算法调查。
