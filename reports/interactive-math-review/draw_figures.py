from pathlib import Path
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from matplotlib.patches import FancyBboxPatch
P=Path(__file__).parent
plt.rcParams.update({'font.family':'Microsoft YaHei','axes.spines.top':False,'axes.spines.right':False,'figure.facecolor':'#faf9f6','axes.facecolor':'#faf9f6','font.size':11})
fig,axs=plt.subplots(1,2,figsize=(13,5.4),layout='constrained')
x=[10000,100000,1000000]
axs[0].plot(x,[.0477,.4619,6.0935],'o-',label='扫描')
axs[0].plot(x,[.0025,.0146,.1497],'o-',label='32 px 网格')
axs[0].set(xscale='log',yscale='log',xlabel='点数',ylabel='历史 P95（ms，对数轴）',title='固定视图：热拾取查询')
axs[0].legend();axs[0].grid(alpha=.15)
lo=[1.430,12.003,82.991];hi=[2.389,12.634,149.121]
axs[1].bar(['1 万','10 万','100 万'],hi,color='#b7c9d0',label='三批 P95 上界')
axs[1].bar(['1 万','10 万','100 万'],lo,color='#337687',label='三批 P95 下界')
axs[1].axhline(1000/60,color='#b75c44',ls='--',label='60 Hz 单帧预算 16.67 ms')
axs[1].set(ylabel='更新至队列完成（ms）',title='单点拖动：完整成本仍随规模增长')
axs[1].legend(fontsize=9)
fig.suptitle('查询很快，整帧仍可能很慢',fontsize=19)
fig.supxlabel('来源：c10-scale-picking.md；历史 Release 数据，本次未复测。两图计时端点不同；右图不含 OS 输入、拾取和显示。',fontsize=10)
fig.savefig(P/'performance.png',dpi=170);plt.close(fig)
fig,ax=plt.subplots(figsize=(12,7));ax.set(xlim=(0,12),ylim=(0,8));ax.axis('off')
boxes=[(1,6.5,10,0.8,'数学内容：参数、函数、约束、教学步骤   [建议新增]', '#e9cfa7'),(1,5,10,.8,'交互会话：命令 / 撤销 / 依赖更新 / 一致快照   [建议新增]', '#e9cfa7'),(1,3.4,4.5,.9,'Matplotlib Adapter\n现有标准 Python 绘图入口', '#b7c9d0'),(6.5,3.4,4.5,.9,'窗口 Host + 编辑协议\n原生能力已有，Python 桥接待完成', '#b7c9d0'),(1,1.8,10,.8,'共享场景与增量更新契约：身份 / Revision / Dirty / Frame', '#c6d6c5'),(1,.3,10,.8,'GX 渲染核心：图元 / GPU 资源 / Surface / Offscreen', '#c6d6c5')]
for x,y,w,h,t,c in boxes:
 ax.add_patch(FancyBboxPatch((x,y),w,h,boxstyle='round,pad=0.06',fc=c,ec='none'));ax.text(x+w/2,y+h/2,t,ha='center',va='center',fontsize=12)
for a,b in [((6,6.5),(6,5.8)),((4,5),(3.25,4.3)),((8,5),(8.75,4.3)),((3.25,3.4),(4,2.6)),((8.75,3.4),(8,2.6)),((6,1.8),(6,1.1))]:ax.annotate('',xy=b,xytext=a,arrowprops=dict(arrowstyle='->',color='#49545b',lw=1.8))
ax.set_title('建议的职责边界：让数学语义独立于绘图后端',fontsize=18,pad=15)
fig.text(.5,.015,'概念设计图，非当前完整调用图；保留现有核心与标准绘图 API。',ha='center',fontsize=10)
fig.savefig(P/'architecture.png',dpi=170,bbox_inches='tight');plt.close(fig)
