# C07 Common 2D Families — Integrated Delivery

**COMMON_2D_LINEAR_FAMILIES_PASS. 全部二维/C07仍OPEN。** 本轮按原始设计中的2D Artist families推进，交付标准API与综合图册，不把新pipeline/ABI计作额外顶层阶段。所有当前范围与未完成项汇总在 [二维总表](c07-2d-capability-map.md)。

## 用户可见交付

- `plot('-o')`、marker-only、step与标准虚线；canonical o/s/^/_/|、full/none fillstyle、markersize/face/edge、markevery。step使用官方processed Path，marker使用官方原始get_xydata，避免在阶梯拐点重复画marker。integer/list与float采样调用固定3.11.2官方_mark_every_path，float场景随官方affine/bbox变化重新选点。
- `scatter`逐点s/face/edge/linewidth与官方ScalarMappable cmap/clim；官方offset mask和非有限中心省略，属性同步筛选。NumPy只做向量化mask/描述数组，Rust复制/验证/量化/持有实际native point styles；一个collection仍是一次instanced draw，不按点生成Python Artists，也不按颜色重排。
- `fill`、exact Polygon、单一简单线性PathPatch、StepPatch、简单PolyCollection和LineCollection，官方路径与setter为权威。每Path只有一个原生资源记录，Python只循环Path/Artist，不循环用户顶点。face/边框分别复用FillSession与LineSession，支持多区域次序、style/data更新、减少path、remove/clear/close。
- 标准hist、stairs、errorbar（x/y及caps/capthick）、stem、stackplot、boxplot实际出图/返回对象与典型更新。12格综合图还包含patch_artist=True的boxplot，与imshow、面透明度、文字同一Figure混排。
- `render`现在包含gpu-marker并注册CollectionSession/marker authority；`scatter`保留为兼容feature别名。两种wheel实际执行同样16个综合方法，没有可选marker分支或skip。

常用图种的实际用法见 `examples/c07_2d_gallery.py`。保持官方Matplotlib入口、Figure/Axes/Artist类型/返回值、setter、autoscale/layout来源，不引入公开绘图API、sync/commit、全局monkeypatch或Agg fallback。draw不新增wait/readback；示例PNG仅来自显式buffer_rgba，不代表savefig或GUI支持。

## 架构与真实性能边界

MarkerScene增加optional Vec<MarkerPointStyle>，属性与points独立revision。GPU复用原descriptor storage：collection headers后追加64B/point appearance records，flags/pad0选择属性base，原point ranges和每collection transform uniform保持。一个instanced draw按原点次序取属性；uniform-only view变更不扫描/上传坐标，style变化只写descriptor。sample4/normal frame仍一次共享FrameUploads/ordered pass/submit。shader legacy编码入口保留，新shape3/4为横/竖butt-ended open markers，填充忽略，只用edge。新native GPU case验证sample1/4半透明点叠加、属性style-only、稳定0上传、长度错误无data变动、后续collection prepare失败保留旧像素，retry=cold。

Private CollectionSession.create_collection增加point_styles可选tuple(sizes,faces,edges,widths)，以及set_point_styles(id,expected_revision,payload,xy=None)。native-endian unmasked float64，shape1D sizes/widths和(N,4) colors；长度0/1/N，非空点要求sizes；source所有cell先验证，包括空集合。负/Fortran/read-only strides在Rust读取；可选xy与attributes一起验证后替换，revision冲突/非法payload/预算错误不改旧entry/counters。successful CPU setters独立缓存，非跨Artist原子事务。accepted_data_bytes仍只统计成功坐标16N，**不统计属性复制/official色彩映射/总内存**。

保留标量scatter fast path；转入vector模式后可以继续传统一样式，避免反复重建mode。官方ScalarMappable在artist.stale时更新颜色；成功submit后发布官方child stale=False。Python仍有O(N) NumPy mask/style validation和官方color mapping，native attributes也有O(N)pack/copy；不存在CPU O(1)、零分配、零色彩计算或性能达标声明。当前color量化sRGB8，linear-light GPU blend，不能宣称Agg encodedRGB像素一致。

MarkerScene旧65536 slot cap移除，采用checked u32、fallible slot reserve；不新增点/线/图像数量帽。GPU buffers受真实device binding/max_buffer_size与u32索引约束；attribute staging采用fallible reserve。未做超大点数/OOM/device-loss压力认证。

虚线复用既有LineDash/compute/ordered stroke编码，官方_dash_pattern已含rcParams/linewidth缩放，descriptor先逆width，native只缩放一次。新增LineDash.with_device_limits opt-in；Figure bridge使用此路线，旧native构造与默认8million vertices/1million屏幕length域保留。新路线生成容量取min(device max buffer/storage)/8和u32，删除人为屏幕length门槛，保留真实0.05px phase预算，并对新路线加入与screen_length成比例的保守f32 segment-rounding误差项。CPU算术测试证明旧容量拒绝保持、新预算可接受大于8million的计算上界、过长屏幕路径按precision预算拒绝、实际预算不足拒绝；这**没有执行百万点/64MiB生成输出硬件压力测试**。现有固定shader pattern ABI仍最多16个展开on/off intervals，明确profile拒绝，不截断；任意pattern长度仍开放。

## 闭合边框纠正

直接把重复首点的closed Path交给open LineSession会缺失第一个角的miter join。审计新增mandatory GPU test，旧候选wheel在首角外侧像素返回白色（应为蓝色），原始red-closed-seam.log保留。修正只在geometry identity变化时向量化去除相邻重复/closing duplicate，将open stroke seam置于第一条边的midpoint，所有官方角成为interior joins。没有重建fill轮廓、offset用户geometry或CPU逐点投影。GPU四角外侧、空心中心、反向轴、alpha拒绝/旧像素保持通过。可见一般stroke仍要求alpha1，避免把opaque native路线伪装成正确的transparent join/overdraw路线；面与marker-only透明度独立支持。

## 综合验收

初始8个新增标准API方法在上一fill_between delivery artifact全部以unsupported失败；初版接线6/8通过，两个薄线fixture颜色137来自4xMSAA边缘而非纯色内部，改用明确5pt内部颜色断言，不扩大RGB容差。Vector迭代发现Matplotlib linewidth getter可返回list：profile先统一np.asarray，boolean selection也在数组化后操作；多linewidths会生成多个solid linestyle条目，按每条无dash检查。尝试透明用户线条在native显式opaque检查失败，撤回放开，不发布透明stroke支持。所有失败raw logs保留；不伪称每个新增native API都先跑过编译红灯。

Final delivery gate **16 required exact named real-wheel GPU product methods，0skip**：
1. Line marker返回类型/颜色、stable0/style-only/data/remove。
2. step原始marker顶点、integer markevery/NaN省略，float markevery与官方采样在正常/反向view对照，stable不再接收点。
3. sampling/reverse/DPI/hidden/unsupported glyph rollback。
4. Polygon面/边、set_xy、PathPatch CLOSEPOLY placeholder与set_path/removal。
5. LineCollection/errorbar x/y+横竖caps像素、set_segments/linewidth/color、container.remove。
6. hist官方n/bins/patches、stem+stackplot、更新、1submit/1buffer。
7. boxplot返回/多图元混排、clear/close释放。
8. standard/custom dashes可见实段+空隙、rc scale/dpi/setter、style不重收坐标。
9. 透明用户线条与custom MarkerStyle transform显式拒绝/保持像素；marker-only alpha正确。
10. scatter逐点colors/sizes/edge widths、cmap/clim、view/DPI、坐标0上传。
11. 同中心点alpha顺序、非法size回滚/重试、set_offsets实际mask处理。
12. stairs set_data、PolyCollection逐面色/set_verts减少区域、remove。
13. 初始化offset mask与sizes/colors匹配省略、unmask替换恢复。
14. owned point styles dtype/shape/mask/stride/readonly/optimistic revision/budget/closed边界子例。
15. unsupported curve Path保留旧像素与修正恢复。
16. closed首角miter/四角/空心/opaque边框范围/反向view。

同一delivery wheel其余 **36原drawing /9scatter /8fill_between /9bar /12imshow+7owned image ABI /15collection ABI /36binding PASS**。历史拒绝fixture随支持域有针对性改动：marker o改仍unsupported的+；native ^拒绝改D；vector size改非法长度；scatter color/mask拒绝改hatch/非有限style等，mask改正向断言；fill_between visible edge拒绝改hatch。方法identities仍强制，增加综合正向验收，不能把旧绿色目录误说成覆盖每个新功能。

Separate render wheel同16方法全部通过，无optional marker omission。Native Figure12/Image7/Fill4/Marker6真实GPU；Marker48CPU+2ignored（此2项未当硬件通过）；dash12CPU。locked all-features与scoped bridge strict render lint通过。core combined strict lib lintFAIL34，诊断均在未修改文件，未跑同feature HEAD控制，未声明全库lint绿。Native执行与self-review，无独立reviewer接口。

## 图册与产物

`output/c07-2d-completion/example-delivery/{first,updated}.png`，1296x1152；两帧前后对照HTML已在Edge打开。稳定帧Line/Marker/Fill/Image sessions成功坐标/矩阵接收增量全0；marker/image upload0、Fill geometry/parameters0；更新273932通道字节改变，1submit/1command_buffer，四session closed=True。均为单场景计数，不是benchmark。图像read工具返回附件但模型不支持显示，因此不宣称肉眼验收。

Wheel/native/source hashes、baseline inventories、exact required methods与precommit HEAD+dirty状态归档在reports/c07-data/2d-*-evidence.json。所有构建locked/offline/CARGO_INCREMENTAL=0，fresh extraction+进程PYTHONPATH，无pip/安装/下载/系统或baseline修改。D盘剩余约25GiB；仅撤回本轮cargo fmt --all引入的36个无关format-only文件，原始工作区clean的tracked files为依据；保留无关experiment。Raw output日志不改，归档文本只规范尾空白/末尾空行。

## 仍然开放

本轮覆盖常用linear-family，**不能宣布二维全部做完**：通用曲线/复合孔洞Path、contour/contourf、pcolor/pcolormesh、pie/Wedge/Ellipse、任意marker/half-fill、透明用户stroke、复杂Legend/Colorbar、nonlinear/custom Axes，以及大规模性能/完整保真仍开放。原始5部分保持：基础闭环、多Axes已有域限定验收；主要2D取得本报告批量结果；必做3D与输出/窗口/交互没有被本报告关闭。C09/C10历史结论不重开。

### Exact delivery hashes

- two-d: wheel SHA256 `39d4e70f650d0b35d10716c0be957510d6bd4e3188e25367a3ebbc0a40e476ed`; native SHA256 `6757876557b2570066a65f64941719fb1856cded1b0a2912de1cf2236e913f2a`.
- two-d-render: wheel SHA256 `6d2c7d1854696c38f68bd46224d95806f46fb004af7d729328ea95b2b8960cf7`; native SHA256 `941bac91bd5346d8ee58f3a59b4d75d9ad229023f81883e2e2e43a7bd229818f`.

Compiled source provenance: precommit HEAD38a30a1 + dirty source; package .py/.pyi bytes independently match both final wheels. No clean-source or independent-review assertion.
