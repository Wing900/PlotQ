# C04 Surface 生命周期探针

直接调用产品 `SurfaceRenderer`，创建隐藏的原生 Winit 窗口与真实 DX12 Surface。无 PNG、像素读回或 GUI 自动操作。隐藏窗口不覆盖真实用户拖动、遮挡、显示器切换及设备丢失恢复。

## 执行

在仓库根，明确要求运行后使用：

```powershell
cargo build --manifest-path experiments/2026-11-15-c04-surface-probe/Cargo.toml --locked --target-dir output/build/cargo
output/build/cargo/debug/gx-c04-surface-probe.exe output/2026-11-15/surface-probe.json
```

输出路径必须尚不存在。应用限定 25 秒；完成或失败都会退出。统一验收入口负责 GPU 互斥与命令日志；独立执行前应确认无人测速。

## 20 个阶段

初始显示、稳定帧、resize、零尺寸 suspend、restore；Instancing/merge 切换；depth/composite/opaque 路由切换；删除同 ID 重建；显式完成等待；clear/reset；静态零扫描/零点上传/零身份查询；清空全部对象并等待回收。

收尾要求 live leases 与 retired ranges 都为零。depth 路由每帧一次提交、一次 present。显示路径不等待 GPU；探针仅在规定阶段显式 drain，用于资源核对。

## 文件职责

- `main.rs`：窗口事件循环、期限、输出和错误退出。
- `scene.rs`：固定模型与共享 renderer 配置。
- `steps.rs`：阶段动作、状态断言及统计记录。

`entered_phase` 使阶段动作只执行一次，Surface 跳帧后重试不会重复删除对象。退出后的额外 Winit 回调由已完成阶段检查拦截。

## 统一入口

见 `cargo accept c04 plan --standard acceptance/standards/c04-frame-v1.json`。`plan` 仅检查配置，真实运行需要 `c04 run --execute-surface`。验收器独立检查完整阶段列表和计数，不依赖输出中的 PASS 字样。
