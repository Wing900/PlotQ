# C10.6 规模拾取与拖动进度

**窗口规模功能已验证，完整性能及结项仍开放。** `native3d_window --picking-points N --picker scan|tiles32|tiles64` 接受 2–1,000,000 个确定性点。相机矩阵、原点、视口和权威数据 generation 决定何时重建投影；仅指针变化不重建。命中沿 `DepthOrder` 排列，移动补丁由稳定 ID 映射到源槽，覆盖预览、高亮和权威点更新。

## CPU Release 对照

960×720、半径 14 px、均匀分布的已投影点。每组 3 批 ×（12 热身 + 120 样本），每次结果都和扫描 oracle 逐 ID 对照。下表为三批 P95 中位数，单位 ms；计时不含投影、排序、候选换选、渲染或 GPU。

| 点数 | 扫描 | 32 px | 64 px |
|---:|---:|---:|---:|
| 2 | 0.000100 | 0.000100 | 0.000100 |
| 10,000 | 0.047700 | 0.002500 | 0.005100 |
| 100,000 | 0.461900 | 0.014600 | 0.044100 |
| 1,000,000 | 6.093500 | 0.149700 | 0.460500 |

百万点下 32 px 网格构建 46.38–50.48 ms（不含输入克隆），热查询 P95 0.148–0.192 ms；扫描同三批 5.621–6.825 ms。原始数据 `output/c10-interaction/scale-cpu-release.csv`；复跑 `cargo run -p matplotlib-gx-core --offline --release --example c10_interaction_probe`。暂保留扫描默认，网格显式选择；此对照没有测相机变化的全链路成本。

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

## 未关闭

真实 OS 输入到提交的 P95、移动相机下的冷拾取、百万完全重叠压力、通用场景替换与预算遥测、OS/DPI 输入矩阵及 60 秒资源验收尚缺。`ScreenIndex` 的 128 MiB 准入只覆盖索引和单查询 payload，不包含 host 快照、排序临时量、候选集合或驱动内存。百万点未达到可承诺的流畅拖动；C10 继续开放。
