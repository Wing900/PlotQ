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

## 未关闭

Release 全链路 P95／queue-complete、移动相机和百万重叠压力、通用场景替换与预算遥测、OS/DPI 输入矩阵及 60 秒资源验收尚缺。`ScreenIndex` 的 128 MiB 准入只覆盖索引和单查询 payload，不包含 host 快照、排序临时量、候选集合或驱动内存。不能将单点 source 写入外推为整帧 O(1)，也不能据此承诺百万点流畅交互。
