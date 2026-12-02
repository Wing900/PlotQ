# M6 连续提交文字生命周期

2026-12-02。v5 fresh wheel，冻结场景卡 `math-m6-v1`。
`output/math-m6/benchmark-v5.json` 保留57个成功帧及随后错误；
`benchmark-v5.log` 为原始堆栈。稳定螺旋线第58帧报 `scene text did not publish`。
此批不构成完整性能样本，未删除失败记录。

定位：managed scene 未执行二维 Figure 已有的非阻塞 device Poll / overlay recycle /
has_submission_room 前置检查。completion callback 未送达，旧文字 atlas pin 累积到在途上限。
原生图元与用户几何未改变；问题处于 backend 帧生命周期。

修复：提取共享 `poll_text_submission_room`，二维和三维 coordinator 在场景变更前调用。
PollType::Poll 不等待GPU完成；只有确认完成的帧才能回收 atlas pin；队列满时返回 FrameBusy，
Python 使用现有窗口 retry timer。没有增加普通 draw 读回、阻塞等待或降低画质。

解除条件：同场景完整三轮连续提交成功、0隐性丢帧，M5旧/新配对不回退，真实窗口与图像回归通过。
最终状态待后续原始证据填写。

## v6 回收修复与二维配对调查

`benchmark-v6.json`：两场景三轮合计1446帧完整提交，稳定/相机档共720帧几何上传为0。
helix stable/view/data P95 为8.776/2.662/4.703ms；surface为5.639/2.260/4.459ms。
所有热帧均低于16.67ms，未发生文字 publish 错误；`window-v6/results.json` 两窗口通过。
上述文字生命周期阻塞已解除。

二维保护仍在调查：v6 新→旧、旧→新两个顺序各3轮，保留全部原始样本并合并为
`m5-paired-six-rounds.json`。stable/view/data P95 变化 +0.12%/+9.20%/+6.11%。
view/data超过冻结5%调查线，未以三维收益抵消。初步分段显示差异主要落在 frontend_prepare，
native_draw分段相近。逐文件比较M5/v6 wheel，既有Python文件仅backend.py和events.py改变。
下一步使用相同教案 CPU profile 与旧Python/新native交叉制品归因；诊断制品不作为发布制品。

轻量无GPU微测 `frontend-micro-cost.json`：新3D类型dispatch每次0.32–0.40µs，
空场景清理0.06–0.08µs；不足以解释毫秒级差异，暂不对该分支做猜测性优化。

四角交叉诊断：`profile-{old,new,oldpy-newnative,newpy-oldnative}`记录CPU profile与thread_time。
旧/新前30帧调用树及调用次数基本一致，总profile时间0.726/0.732s；未见新增毫秒热点。
Windows thread_time逐帧显示15.625ms量化，不能直接作为12ms单帧CPU时长证据。
`cross-oldpy-newnative.json`和`cross-newpy-oldnative.json`均在第三轮view/data显著放慢，
前两轮P95约11–13ms，第三轮约40ms，且由不同native版本复现。保留原始诊断制品和样本。
尚未证明回退源于M6代码；继续核查跨轮GC/调度，冻结5%门槛保持不变。

纯旧M5复现：`round-old-profile`、`round-old-collect`；新版对照`round-new-collect`。
强制轮间GC后，旧版前两轮view/data P95约12ms，第三轮46.37/42.87ms；
新版第三轮36.80/45.62ms。GC未解除跨轮放慢；调度/线程竞争仍属未证实假说。
因此新增独立进程配对协议：每进程只运行原M5的一轮完整cold1/stable60/view60/data120，
旧→新、新→旧、旧→新交错，共各三轮，不删帧、不改场景/画质/端点/5%调查线。
`math_log_benchmark.py`默认仍为原三轮；`--rounds 1`由`math_3d_paired_2d.py`编排。
该协议用于隔离已由纯旧M5复现的跨轮状态，旧同进程失败证据持续保留。

v7独立进程配对`m5-isolated-v7/paired.json`：旧/新各723帧，stable/view/data P95分别
13.299/14.004/14.946ms与13.909/14.082/14.724ms，变化+4.59%/+0.56%/−1.48%，
均未越过5%调查线；cold P95变化+0.35%。不丢弃异常帧，不改环境线程设置。
旧版单独复现和新旧交叉制品均证明跨轮污染先于M6；进程隔离后未复现第三轮阶跃。
本次M6二维保护调查解除。跨轮底层根因仍未确定，作为既有M5长进程性能限制保留，
不据此宣称长进程尾延迟已修复。最终v7产品/窗口证据见合入记录。

## v7 最终连续场景复测与已知波动

`benchmark-v7.json`保留完整1446帧且全部submitted；螺旋线三轮热帧均达标。
同进程随后曲面的stable/view/data P95为19.008/15.353/45.251ms，
stable与data越过16.67ms冻结预算。v6同协议曾达标，不能用它替代v7失败。
曲面首/次/末轮data P95为48.086/48.315/13.312ms；尚未确定成因。
最终wheel的28项Python产品、M6/M4/M5真实窗口与native camera6/managed1均通过；
源码最小feature/workspace检查通过，同feature/toolchain lint冻结M5对照37条=37条，无新增。
正在对单独曲面完整三轮做v6/v7对照，以区分跨场景运行状态和版本差异；不删原样本。

单独曲面三轮对照`surface-alone-v6.json`/`surface-alone-v7.json`均达标，data P95为4.378/4.248ms。
随后按原两场景×三轮协议完整重放`benchmark-v7-replay.json`：1446帧全部submitted，
720个stable/view帧源几何上传0，所有热档P95低于16.67ms；1/1440热帧超预算。
没有修改产品代码、输入、画质、轮数或预算，没有在draw加入wait/readback。
最终场景复测通过；此前异常的底层根因未确定，保留为批次尾延迟波动限制，不能宣称稳定显示帧率。
该记录同时保留失败与通过批次；再次稳定复现时按同一冻结预算重开调查。
