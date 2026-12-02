# 数学引擎性能停线：CLOSED（M0–M4声明域复验完成）

2026-12-02，用户已明确授权完成 M4 所需测试。以下保留调查历史；最终解除依据见文末。
实测 wheel v6、Intel Iris Xe / DX12、4×MSAA，标准离屏课堂场景出现预算外帧。
复现：`tools/math_scenes_check.py --backend gx --output <fresh-dir>`，以 wheel v6 解包路径作为 PYTHONPATH。
原始回执：`output/math-engine/scenes-v6/results.json`；相同输入官方参考：`output/math-engine/scenes-agg/results.json`。

- 积分 a=1 更新 draw 60.05ms，frontend 25.17ms、native 34.79ms、44 passes。
- 场图 stable draw 109.96ms，frontend 83.26ms、native 26.46ms、1211 Fill draws；矩阵与几何上传均0。
- 冷启动独立记录，不把这些少量样本当作 P95；更新已明显超出 M0 的16.67ms目标。

暂停相关功能的合入与扩面。保留失败数据，推进正确性和同条件重放；不得将上述场景标记性能 PASS。
疑似层：透明 gridline 导致全 Figure stroke 多 pass；布局与逐 Artist/Path 提取开销；QuadMesh 每 cell draw；FillBetween 逐次通用多边形验证/三角化。
候选方案需由 profiler 与旧 wheel 配对定位：按不透明/透明 stroke 实际需求排 pass；稳定布局缓存必须完整响应 axes/text/DPI/limits 失效；相邻兼容 fill 合批保持 painter 顺序、mask、clip 和独立坐标/颜色失效。
完整预算卡与三轮旧/新原始数据待补。解除条件：同场景正确性、旧快路及性能门通过，附 merge 报告。

## 调查增量（停线保持 OPEN）

- profiler v6：FillSession.set_paths 占20帧0.239s；简单环验证的全边对扫描为主要原因之一。新增源坐标 AABB broad phase，保留原精确交叉谓词；2项与穷举对照测试通过。v8 同项降至0.021s。
- 混合透明帧按 slot 的已验证 alpha 决定 depth pass；修复 v7 对不透明 slot 的 plan-wide 拒绝。v8 alpha6项通过；普通 encode-all 仍拒绝 experimental plan。
- 连续 Fill 仅在相同有效 clip 且无其他图元穿插时合批，保持 index painter顺序和独立 object参数。v8 FillBetween8项通过。场图1211→48 fill draws。
- v9 复用同 target/DPI/font 的 MetricsRenderer；Axis 布局调用官方定位函数，保留每帧 locator/formatter 求值，复用本帧 tick list。标准绘图36项通过。
- 三轮积分更新 P95：v6 36.218825ms；v8 21.03705ms；v9 16.65835ms。v9 stable P95 8.757715ms；更新726帧中36帧超16.67ms。所有原始样本分别保留 baseline-v6/v8/v9.json。
- 场图 profile v9 显示88次/帧 FancyArrowPatch.get_path（校验与sync各一次）重复求解；v10 分离参数 profile 与 geometry，待复验。源改动与各 wheel 应分开记录，禁止用最新源码替代旧 wheel来源。

## v11–v19 复验记录（最终门仍待收齐）

- v11b/v12/v13 完整积分更新 P95 仍在16.8–17.5ms附近，未解除停线。原始文件保留。
- v13 将 axes ticks/gridlines 的 Line2D 模型保留在 native Decorations；稳定帧与 restyle 点扫描/上传为0。
- v14 开始按每 label 的 chunk 容量复用 ResidentText，避免每次数字或位置变化重建 atlas。v15 非阻塞 Poll 归还完成资源；v17 在 GPU 在途上限前返回 FrameBusy，Surface 延迟重试，不增加普通 draw 等待或读回。
- 200次数字更新冷/热逐像素检查暴露 atlas 邻接字形串色，v17 失败日志保留。v18 改用局部 texel 和边界检查，11项教学契约通过；随后扩展 T3 参考发现 floor 对插值误差敏感，6项复用测试中5项失败。原 shader 同条件6项通过，确认属于新改动回退。
- v19 使用像素中心对应的整数 texel 索引（round），保留字形边界检查；6项 T3 复用参考重新通过，四向旋转与 fresh wheel 复验进行中。不放宽像素容差。
- v18 三轮完整卡726更新：P50 9.35875 / P95 10.61115 / P99 12.413875ms，预算外2帧；稳定180帧P95 8.15789ms。十万点卡更新P95 10.82925ms，预算外5帧，稳定P95 8.60091ms。v18包含已发现的文字参考回退，仅作阶段测量，不是最终放行依据。
- 旧HEAD共有域720更新P95 35.111375ms，v18共有域10.12163ms；官方Agg完整卡P95 21.6508ms，端点分别为queue submit与CPU raster，不能换算显示延迟或同画质GPU加速倍数。
- 40项显式启用的 core GPU 测试通过；343项CPU测试通过。旧HEAD/候选core同all-features Clippy诊断各37项，按code/message/source path逐项对照无新增。bridge strict Clippy通过，六组feature编译通过。


## 最终解除：v19

已完成正确性、旧快路、sample1/4、真实窗口及同条件性能门。最终133项Python通过；native Figure35、T3复用6及旋转8通过。早期失败未删除，v18文字回退由v19局部整数texel采样修复，未放宽像素容差。

三轮完整M0更新P95 10.052375ms（0/726预算外）、十万点11.0803ms（3/726预算外）；stable点扫描/点上传/fill几何/image矩阵均0。旧HEAD共有域P95 35.111375ms，v19 10.74096ms，无旧快路回退。M0冻结CPU门满足。

画廊三轮及触发冷启动调查后的完整复测三轮均保留。合并六轮统计cold回退2.49%，在5%原容差内，热帧均改善；场图stable/view/update总P95从126.587/110.919/221.162ms降至65.933/57.494/163.803ms。连续Fill合批及重复几何求值问题已修复，官方求解成本独立公开，未用数量帽或画质降低规避。

真实FIFO窗口更新P95 17.119075ms含acquire/present调用；GPU完成/scanout未测，不宣称窗口P95低于16.67ms或全画廊60Hz。其端点和DPI与M0离屏分列。此限制在新窗口基线及最终报告明确保留。

解除本批实现与本机交付停线；不扩大API或设备承诺，不自动授予未测功能PASS。完整命令、证据、残余风险和回滚见[最终合入报告](math-m2-m4-merge.md)。


## v20 最终窗口DPI修复与再封存

视觉自审发现v19首次创建把逻辑尺寸当物理尺寸，150%缩放导致Figure英寸缩小及说明截断；改为winit LogicalSize，既有resize PhysicalSize保持。新增原Figure英寸不变断言，真实窗口R/V/Space、拖动/取消/resize/idle/多窗重开均重新通过，截图已自审。没有通过缩小字体规避问题。

v20完整M0三轮P95 9.803175ms，更新0/726、stable1/180预算外；十万点11.4098ms，更新3/726、stable0/180预算外。新窗口基线1440×1080/150DPI，FIFO P95 17.12175ms，单列其等待端点。v20核心渲染/shader与v19相同；133项Python、workspace/bridge最终复验通过后封存v20。声明域停线解除，其余限制不变。
