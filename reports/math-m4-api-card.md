# M4 场图接入卡：声明域验收通过

先标量图与 contour，再 arrow/quiver，最后 streamplot。沿用官方求值与返回对象，不替换积分器或等值线提取算法。
范围：线性直角轴；imshow nearest、QuadMesh flat 与 contour 既有声明域；FancyArrow 普通参数；Quiver 普通 offsets、angles='uv'/'xy'/角度数组、scale/scale_units、pivot 与 set_UVC；streamplot 官方 LineCollection 与 FancyArrowPatch。
不承诺：非线性轴、自定义投影、任意 Artist 子类、自定义路径特效、QuiverKey。已有未支持选项明确拒绝。

所有权：U/V/C 由官方 Quiver.set_UVC 复制、mask 并维护；GX 不写用户数组。Quiver 使用官方 _init/_make_verts，结果经 NumPy 向量化转换为显示几何，然后复用 native Path/Fill 资源。对无 Setter 的公开配置属性进行值/身份失效；未通知的 in-place 数组修改不在声明域。
更新成本：set_UVC 或 view 变化需要重新生成箭头显示几何；稳定帧复用 Path 身份。colors 变化应更新样式；稳定帧不重算几何。大量箭头若逐 Path Draw 超预算触发性能停线，不能以数量帽规避。
streamplot 求解在官方构造器内计时，draw 计时独立；更新场需移除旧 lines/arrows 后重新调用官方 API，返回容器保持官方类型。

验收：动态 Z/contour、位置与 U/V/C 更新、方向、反向轴、resize、mask、norm/cmap、set_clim，solver/prepare/draw 独立时间。标量和向量至少各一场景。
连续兼容Fill已合批，场图稳定48 draws；v20专项、grid/curves目录、Agg颜色内部像素与真实Space换场通过。三轮＋复测三轮的求解/绘制证据见gallery-v6/v19与recheck.json；六轮完整换场P95为163.80ms，不承诺全画廊60Hz。详见最终合入报告。
