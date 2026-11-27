# C10.6 规模拾取与拖动进度

**C10.6声明域验收通过，C10原生首版已结项。** [最终审计](c10-native-interaction-closure.md) 和 [最终Windows矩阵](c10-window-acceptance.md) 已补齐；以下分轮数据及旧测试计数保留测量历史。

## CPU Release 对照

960×720、半径 14 px、均匀分布的已投影点。每组 3 批 ×（12 热身 + 120 样本），每次结果都和扫描 oracle 逐 ID 对照。下表为三批 P95 中位数，单位 ms；计时不含投影、排序、候选换选、渲染或 GPU。

| 点数 | 扫描 | 32 px | 64 px |
|---:|---:|---:|---:|
| 2 | 0.000100 | 0.000100 | 0.000100 |
| 10,000 | 0.047700 | 0.002500 | 0.005100 |
| 100,000 | 0.461900 | 0.014600 | 0.044100 |
| 1,000,000 | 6.093500 | 0.149700 | 0.460500 |

百万点下 32 px 网格构建 46.38–50.48 ms（不含输入克隆），热查询 P95 0.148–0.192 ms；扫描同三批 5.621–6.825 ms。原始数据 [热查询CSV](c10-data/scale-warm-release.csv)；复跑 `cargo run -p matplotlib-gx-core --offline --release --example c10_interaction_probe`。暂保留扫描默认，网格显式选择；此对照没有测相机变化的全链路成本。

## DX12 窗口

2/10k/100k 的注入拖动烟测完成；百万点最终复跑完成拾取、稀疏拖动、定时 owner 确认和 350 ms 受控空闲。百万点拖动确认为 **32 bytes source / 4,000,000 bytes index / 80 bytes uniform**，一个 CPU sort、零新 buffer/bind group。最终 debug 单次冷按下处理 2,803 ms、注入移动至提交 592 ms，不能视为 release、P95 或物理显示延迟；早期看门狗和 OS 重绘中断失败均保留在日志。三点旧烟测仍为 scatter 32 + line 16 bytes source。

日志 `output/c10-interaction/scale-drag-{2,10000,100000,million-verified}.log` 与 `scale-small-final.log`。核心 22、窗口 26、相机 5、真实 GPU 10；all-features check 及无 GPU core strict Clippy 通过。

## Release 拖动与转动对照

960×720，1×采样，22 px 散点，实际 GX 离屏绘制。每行 3 批，每批 12 热身 + 120 样本；各帧等队列完成后开始下一帧。下表为三批 P95 的最小–最大范围（ms）。Drag 从单点补丁前开始计时，Orbit 从相机参数更新前开始计时；不含 OS 输入事件、拾取、高亮、窗口呈现或 readback。Queue completion 含 CPU 更新、提交及等待，不能代替 GPU 时间。

| 点数 | 工况 | 更新到提交 P95 | 更新到完成 P95 |
|---:|---|---:|---:|
| 2 | drag | 0.302–0.436 | 0.636–0.910 |
| 2 | orbit | 0.254–0.355 | 0.607–0.697 |
| 10,000 | drag | 0.705–1.062 | 1.430–2.389 |
| 10,000 | orbit | 0.524–0.985 | 1.144–2.887 |
| 100,000 | drag | 4.692–5.754 | 12.003–12.634 |
| 100,000 | orbit | 5.343–10.843 | 12.106–18.210 |
| 1,000,000 | drag | 45.887–108.531 | 82.991–149.121 |
| 1,000,000 | orbit | 45.168–106.849 | 77.526–144.383 |

每个采样帧断言一次排序、4N 字节 index、80 字节 uniform、零 buffer/binding 创建；拖动 32 字节 source，转动 0 字节。百万点完成时间批间差异显著；未控制后台负载，不把单批最低值当作稳定成绩。

真实 Release DX12 百万点窗口单次冷按下处理 **222.934 ms**，注入移动到提交 **47.973 ms**，确认后空闲 350 ms 零提交、零应用重绘、零传输。该窗口读数是单次样本，未形成窗口 P95。百万点和十万点 GPU 合同另证实 no-op/非法补丁不写入，随后主动重绘只写相机 uniform，不重复排序及索引上传；Release 局部上传合同 4/4 通过。

原始数据：[Release CSV](c10-data/scale-drag-release.csv)。窗口日志 `output/c10-interaction/scale-window-million-release.log`。复跑：`cargo run -p matplotlib-gx-core --offline --release --features gpu-text --example c10_drag_probe`。

## 移动相机冷拾取与完全重叠（Release CPU）

初轮诊断：四档点数，960×720、14 px 命中半径，正交相机每样本转动 2°。每组 3 次预热、24 个样本，nearest-rank P95。每个视角以 `DepthOrder` 计算绘制秩，逐次验证两个网格的命中 ID 与扫描结果完全一致。`cold_sum` 为各样本的相机求解及排序（含输入快照复制）、投影、策略建表和查询之和；策略间的诊断克隆、候选构造、渲染、OS 输入均不计入。

| 点数 | 扫描冷路径 P95 (ms) | 32 px 冷路径 P95 (ms) | 64 px 冷路径 P95 (ms) |
|---:|---:|---:|---:|
| 2 | 0.001 | 0.002 | 0.002 |
| 10,000 | 0.589 | 1.074 | 0.988 |
| 100,000 | 7.749 | 13.491 | 12.327 |
| 1,000,000 | 109.168 | 181.325 | 175.767 |

百万点拆分：相机与排序 P95 45.001 ms，投影 60.183 ms，32 px 建表 78.960 ms（单项 P95 不相加）。固定视图的热查询可受益于网格；本组移动相机场景冷路径中扫描更快，保留现有扫描默认及显式网格选项。

**百万完全重叠**：输入按反向秩放置，逐样本核对全部 1,000,000 个 ID、默认选中与下一候选。扫描／32 px 网格热查询 P95 分别 12.351／11.714 ms；随后构造换选集合 P95 分别 43.824／43.539 ms。此处为预投影 CPU 极端工况，未做百万重叠窗口 GPU 绘制。

[原始数据](c10-data/scale-cold-overlap.csv)。复跑：`cargo run -p matplotlib-gx-core --offline --release --example c10_interaction_probe -- --cold-overlap`。

## 场景替换

窗口适配层先校验快照及 ID，再安装 resident scatter；成功后才取消旧编辑、丢弃待处理移动/候选/投影缓存，并解除线槽引用。保留仍在场景中的稳定 ID，禁止重新接纳已退役 ID（会话上限 200 万退役 ID，超过即拒绝替换）。拒绝重复 ID、非有限坐标和渲染器安装错误时保留原状态。旧确认仍走原请求验证，无法覆盖换场后的新编辑。线拓扑及最后权威坐标保持不变；此接口未扩展到 Python 或 CSV。

窗口控制器回归覆盖重复 ID、非有限坐标、注入安装失败、重排、解绑、迟到确认及退役 ID；DX12 三点重排真实安装写入 96 字节 scatter source，随后完成延迟确认和受控空闲。见 `output/c10-interaction/scene-replace-{red,window}.log`。

## 最终复核与支持边界

最终移动相机/完全重叠均为3批×12预热+120样本，[最终CSV](c10-data/scale-cold-overlap-final.csv)。当前`--cold-overlap`使用此样本量，前节24样本保留为初诊。百万冷路径P95：scan101.885–107.710ms、tiles32 172.450–174.822ms、tiles64 166.627–170.381ms。百万完全重叠query P95：scan11.813–13.376ms、tiles32 11.238–12.359ms；Candidates另为scan40.804–43.461ms、tiles32 41.926–44.967ms。未做百万全重叠GPU overdraw。

固定视图热查询建议2点并列留scan、10k/100k/1M用tiles32。移动相机冷成本更高，实际窗口仍默认scan，网格显式选择，未宣称全局最优。

初轮OS窗口12+120样本P95为8.310/11.373/47.023ms，picker为scan/tiles32/tiles32，注入间隔35/100/300ms。后续十万批次17.2545ms说明数值不构成稳定保证。最终脚本三档各12项功能矩阵另以ChecksOnly通过，无新增P95；[完整输入报告](c10-window-acceptance.md)。

核心22、窗口31、相机5、GPU11共69项最终测试通过；all-features check、无GPU核心/CPU探针严格Clippy通过。最终百万scan/grid烟测均重验受控350ms零提交/请求/数据传输。资源生命周期/60秒内部长测见 [资源报告](c10-resource-acceptance.md)。

ScreenIndex的128MiB只覆盖索引和单查询payload，host快照、排序、Candidates、allocator与驱动在外。跨多DPI硬件、GPU timestamp与scanout缺测；全GPU严格Clippy35条旧诊断保留。百万点无60Hz或流畅拖动承诺。
