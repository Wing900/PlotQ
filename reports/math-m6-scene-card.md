# M6 冻结场景卡 v1

2026-12-02。用户已明确授权完成实现及全部验证。单执行者；dirty 工作树保留。

- 环境：Windows / 本机硬件 DX12，960×720，100 DPI，4×MSAA；实际适配器/驱动记录入运行证据。
- 场景 A：1024 顶点螺旋线＋3 个不透明圆点；场景 B：49×49 规则函数曲面，官方默认采样，单色 shade=False。
- 相机档：固定几何调用 view_init；更新档：Line3D.set_data_3d、公开散点 Setter；曲面 remove 后 plot_surface 重建。
- 每场景三轮；cold 1、stable 60、view 60、data 120。保留全部样本，报告 P50/P95/P99 与超过16.67ms数量。首档目标热帧 P95 <16.67ms；未达标登记停线并排查。
- 固定几何旋转：source geometry_upload_bytes=0。resize 保留源几何；显示范围改变仅轴三线可重建。
- 旧 M5 wheel 用同一三维脚本记录明确拒绝；二维 M5 log 与 M4 窗口旧/新同条件复跑，P95 回退超过5%调查复测。
- 性能端点：Setter→submit，离屏读回仅在独立正确性核验调用。真实窗口交互单列；GPU completion / scanout 若无仪器则 NOT_MEASURED，不以提交帧率冒充显示帧率。
- 正确性：正交/透视已知 XYZ 地标与官方投影像素中心误差≤1.1px；曲面使用官方已选面边界；同帧深度曲面与线/点前景契约；异常保留上一成功图，修正可重试。
- 生命周期：多对象、不同行列采样、隐藏、删除、remove/rebuild、DPI/resize、空场景、窗口关闭；普通 draw readback_count 不增。
- 交付：fresh release wheel、两份标准教案、GPU/数值/窗口日志及图像、原始性能样本、源码/制品 hash、合入记录。未验证项不标 PASS。
