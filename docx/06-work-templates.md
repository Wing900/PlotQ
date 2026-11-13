# 可复制的工作模板

以下模板只定义填写内容，不构成实际执行或通过记录。临时任务指令、命令文件、提示词和方案草稿统一放 `tmp/<task-id>/`；已采纳的设计/规范更新到 `docx/`，正式结论与交接放 `reports/`，运行证据放 `output/`。临时目录被 Git 忽略，禁止只在其中保留唯一证据；不必把每次助手指令都转成永久报告。

## 1. 每日任务卡

```markdown
# YYYY-MM-DD：<一个能力单元>
状态：planned / implementing / ready-to-validate / validating / reviewed / accepted
负责人：
关联假设：Hxx

## 问题与目标
用户可观察的行为；当前瓶颈证据；今天只解决什么。

## 实现边界
Rust 模块、输入输出、数据规模、单位、所有权、错误。
必要 Python 薄层；本轮不支持的语义与显式处理。
路线：模块优先 / Rust 探索优先。

## 文件职责与依赖（编码前填写，交付时更新）
文件 → 单一职责 → 状态 owner → 允许依赖：
已有模块如何复用；需要新增/拆分的职责及理由：
CPU/GPU 计算位置：
静态 / 平移 / 缩放 / 数据更新的扫描、分配、上传与等待：
约 500/800 行审查触发文件；产品/测试行数；拆分或保留理由：
算法/ABI/缓存协议是否变化；重构保持证据：

## 每帧工作与调度（热路径任务必填，按04第3.2节）
静态 / 平移 / 缩放 / 数据 / 样式-alpha / resize-DPI：
各类变化必须重做什么，复用什么；缓存键与实际依赖：
CPU扫描/计算、GPU计算与光栅化；复制/上传次数及字节：
draw / dispatch / render pass / compute pass / resolve / submit / wait：
复用的上传/资源/调度机制；新增机制的唯一owner与必要性：
帧事务身份、commit/abort/retry、迟到确认与回调：
空闲/在途/废弃资源的总容量与数量上界；超限退路：
对照与候选省掉了哪些重复工作，增加了什么固定成本：
上述内容的证据等级：估算 / 已测 / 未测：

## 预先约定的验收
语义断言：
官方场景 / frame_id / 关键区域：
图像阈值与 Baseline 版本：
性能成功条件、可接受回归与停止条件：
资源预算：

## 运行范围
用户要求运行的内容：<尚未要求时写未授权运行>
环境与命令：<工具未实现时写待实现，不虚构可执行命令>

## 结果与下一步
已运行 / 未运行；原始证据路径；采用、拒绝或继续调查。
```

## 2. 模块说明

```markdown
# <模块名>
职责：
输入/输出及单位：
允许依赖 / 禁止依赖：
内部文件职责、公开 re-export 与状态 owner：
增长文件审查与保留理由：
权威状态、所有权、生命周期：
更新分类与失效规则：
每帧遍历、分配、复制、上传和跨语言次数：
draw/dispatch/render-compute pass/resolve/submit/wait；计数范围：
共享上传/回收与调度接口；事务身份和异常收尾：
容量预算与溢出处理：
并发、错误、关闭行为：
对应单元/API/图像/性能用例：
能力状态：experimental / accepted / unsupported
已知限制及报告：
```

## 3. 实验与验收报告

```markdown
# YYYY-MM-DD：<实验问题>
## 问题
## 假设
## 方法
对照与候选只改变什么；正确性、性能和探针组如何分离。
## 环境
源码 commit 或内容哈希、dirty diff 身份、锁文件、实际包导入路径、
OS/CPU/GPU/驱动、字体、画布/DPI/颜色协议、电源/线程设置。
## 命令
仅填真实执行命令与退出状态；未执行明确写未运行。
## 原始数据路径
run_id、manifest、输入哈希、raw、traces、差图与 metrics。
## 结果表
语义、全图、关键区域、人工审核、资源、逐轮性能。
整帧逐轮p50/p95、上传次数/字节、pass/draw/dispatch、分配/复用与内存。
动态中间帧、取消/扩容/预算退路；原型与最终产品证据分别记录。
未测项填写 N/A 或 NOT_RUN，附原因。
## 结论
支持/拒绝哪个假设；局部与整帧结论分别描述。
## 局限
样本、测量端点、兼容路径、设备范围、未运行项。
## 下一步
最小实现/验证动作，是否扩大语义面。
```

## 4. run.json 字段示意

```json
{
  "schema_version": 1,
  "run_id": "YYYY-MM-DD-HHMMSS-slug",
  "status": "NOT_RUN",
  "started_at": null,
  "source": {
    "commit": null,
    "dirty": null,
    "source_manifest_hash": null,
    "lockfile_hash": null
  },
  "environment": {
    "os": null, "cpu": null, "gpu": null, "driver": null,
    "rust": null, "python": null, "matplotlib": null,
    "matplotlib_import_path": null, "font_hashes": []
  },
  "case": {
    "scene_id": null, "input_hash": null, "seed": null,
    "frames": [], "width_px": null, "height_px": null,
    "dpi": null, "dpr": null, "baseline_id": null
  },
  "command": [],
  "relevant_environment_variables": {},
  "warmup_protocol": null,
  "measurement_endpoints": [],
  "artifacts": [],
  "summary": null
}
```

真实 run.json 由 Runner 自动生成。尚未运行时无须为了填模板手工创建 output 文件。环境记录采用相关变量白名单，避免把 Token、私钥或完整环境机密写进产物。无 Git 时记录源码清单哈希并明确缺少 commit；dirty 工作树需要补丁/清单才能精确复原。

## 5. 提交说明

```markdown
<类型>(<模块>): <具体变化>

问题与行为变化：
支持范围及限制：
验证：<实际命令 / 结果，或未运行与原因>
图像与审核：<Baseline、case、报告、审核记录>
性能：<同轮整帧结论与口径，或无性能主张>
证据：<报告路径、run_id、源码身份>
状态：Draft / 实验结论 / 已验收能力
```

## 6. 每日收工交接

```markdown
# YYYY-MM-DD 交接：<slug>
当前状态：
今天完成：
修改模块及接口：
已运行验证与证据：
未运行项及原因：
实验判决 / 图像审核 / 性能结论：
已知问题与禁止沿用的错误假设：
commit 或源码内容身份：
明天第一步：<具体文件、动作、输入、预期结果>
环境与用户运行要求：
```

## 7. ADR 最小模板

```markdown
# YYYY-MM-DD ADR：<决策>
状态：proposed / accepted / superseded
背景与问题：
候选方案：
依据：<报告与证据，尚未验证明确写假设>
决策与适用范围：
收益、代价与风险：
接口/目录/兼容影响：
撤销或复盘条件：
后续修订：<只追加历史修订>
```
