# ADR-002：Python 更新边界的最小协议（P1 探针）

日期：2026-11-10。状态：**probe executed / binding NOT_RUN**。执行：ds1017。

## 1. 问题

薄绑定必须回答：数据怎样从 Python 移交 Rust；`set_data`/样式变更怎样进入 commit；Getter 看到哪个 Revision；原地修改数组怎样识别。本轮不实现 PyO3 绑定，先用锁定官方 Matplotlib 3.11.2 实测其真实语义，再给出可落地协议与用户可见限制。

## 2. 实测事实（可复现）

证据：`output/2026-11-10/<HHMMSS>-ds1017-p1-python-b/facts.json`，探针 `experiments/2026-11-10-python-boundary/probe.py`，官方 wheel 环境、Agg。

| 事实 | 实测值 |
|---|---|
| `copy.copy(ndarray)` 是否共享内存 | 否 |
| `set_data` 后修改输入数组是否影响已存数据 | 否（set_xdata/set_ydata 各做 `copy.copy`） |
| `get_xdata(orig=True)` 是否返回内部对象本体 | 是（同一对象） |
| 修改 Getter 返回数组是否改变 line 数据 | 是（直接改 `_xorig`） |
| `get_xdata(orig=False)` 与原始数组是否共享内存 | 否（recache 生成独立数组） |
| 首次绘制前经 Getter 原地改 `_xorig` 是否进入画面 | **否**（`plot` 自动缩放阶段已 recache，缓存不失效） |
| 绘制后原地改 `_xorig` 是否进入画面 | 否；`recache_always()` 后才可见 |
| 是否存在公开 Revision/版本号 | 否（`dir(line)` 无 revision/data_version） |
| 样式 Setter 是否只置 stale | 是（`stale=True`，无数据版本） |
| 非连续输入是否被复制 | 是；processed 数组未必连续 |

源码依据：`../matplotlib/lib/matplotlib/lines.py` `set_xdata`（`copy.copy(x)`、`_invalidx=True`、`stale=True`）、`get_xdata`（`orig=True` 直接返回 `_xorig`；否则 recache 后返回 `_x`）、`set_data`（委托两者）。官方没有“数据 Revision”概念，只有 `stale` 布尔与内部 invalid 标志。

## 3. 建议协议（尚未实现）

```text
Python 显式入口: commit(x, y, style) -> Revision
        ↓ 边界一次性校验/复制（默认 float64、C 连续、长度一致）
Rust LineData（拥有数据）+ Revision 单调递增
        ↓
draw 只消费最近一次成功 commit 的快照；Getter 返回 (revision, 只读快照)
```

- 数据移交：默认在边界复制为拥有型 `LineData`（与本轮实测 `set_data` 复制语义一致），复制字节与 dtype/stride 转换计数入帧成本；需要借用时另设显式 borrow API，并要求调用方承诺绘制完成前不修改。
- 更新入口：`set_data`/样式变更映射到显式 `commit`。仅样式变化进入 style epoch，不重建几何；数据变化使旧 mesh/缓存失效。
- Getter：返回 commit 时的 Revision 与快照。禁止返回可写内部数组（官方 Getter 返回本体、修改却可能被缓存忽略，是必须避免的坑）。
- 原地修改识别：Python 侧不存在自动可靠机制。候选：
  1. 要求用户显式重新 `commit`（首期推荐）；
  2. 可选内容指纹（哈希/版本）在 draw 前检查，O(N) 成本须显式开启并计入；
  3. 若做兼容扫描，必须单独计数并标注为兼容路径，禁止每帧无条件扫描整棵 Artist 树。
- 用户可见限制：不宣称自动兼容全部 Matplotlib Setter；不 monkeypatch；样式/数据入口白名单化，未知 Setter 显式报不支持。

## 4. 未运行

- 未创建 `gx-python`、未安装 maturin、未运行 PyO3 探针；数组借用/GIL 释放/异常映射均未验证。
- 未验证多 Figure、事件循环与 Resize 下的 Revision 收敛。
