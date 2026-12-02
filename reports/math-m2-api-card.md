# M2 几何与微积分：实施卡

状态：声明域运行验收通过。最终wheel v20；完整证据见 math-m2-m4-merge.md。

支持范围：线性直角轴；现有 Circle/Ellipse/Polygon、区间填充、axhline/axvline/span 继续复用官方 Path 和混合坐标。
补充 AxLine 两点或点+斜率，包括水平/垂直线和反向轴；官方 get_transform 负责求视窗交点，GX 消费两个显示坐标。只转换常数规模的两个端点；基础 Line2D 不进入此路径。
Annotation 首档：xycoords='data'，textcoords='data'/'offset points'/'offset pixels'，无 arrowprops / bbox / TeX。官方 update_positions、_check_xy 负责位置与 annotation_clip。
未承诺：任意 Annotation 坐标 callable、跨 Figure 坐标、文字边框与箭头式标注；必须明确拒绝。

更新序列：创建→draw→Setter 改几何/标签→draw_idle→反向轴→resize→移除；拖积分上限 0/1/2→Escape→release。数学值 a³/3；面积 Path 由官方 FillBetweenPolyCollection.set_data 更新。
检查点：图像、官方返回对象、最终 release、取消、移除资源；变换变化不改用户数组；旧 Line2D 样式更新不重新上传数据。
v20教学专项、标准目录及真实窗口通过；a=0/1/2、reverse/resize截图保存在output/math-engine/scenes-v19。性能与所有未测项见最终合入报告。
