import sys,json,time,argparse
from common import *
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from mpl_toolkits.mplot3d.art3d import Poly3DCollection
class Engine:
    def __init__(self,window=False):
        self.figure=Figure(figsize=(W/100,H/100),dpi=100,facecolor='white')
        self.window=window
        if window:
            import tkinter as tk
            from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg
            import ctypes
            ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
            self.root=tk.Tk();self.root.title('Matplotlib Agg math wave');self.root.geometry('1200x780')
            self.canvas=FigureCanvasTkAgg(self.figure,master=self.root)
        else:self.canvas=FigureCanvasAgg(self.figure)
        self.ax=self.figure.add_axes([0,0,1,1],projection='3d',proj_type='ortho');self.ax.set_axis_off()
        self.ax.set(xlim=(-2,2),ylim=(-2,2),zlim=(-1.2,1.2));self.canvas.draw()
        self.origin=self.ax.transData.transform([0,0]);self.unit=self.ax.transData.transform([1,1])-self.origin
        self.cameras=json.loads((ROOT/'cameras.json').read_text());self.matrix=np.eye(4);self.ax.get_proj=lambda:self.matrix
        self.poly=Poly3DCollection([],edgecolors='none',linewidths=0,antialiaseds=False,zsort='average',shade=False)
        self.ax.add_collection3d(self.poly,autolim=False);self.previous=None
    def draw(self,p):
        started=time.perf_counter_ns();changed=self.previous is None or any(p[k]!=self.previous[k] for k in ['a','k','phase'])
        faces=colors=None
        if changed:faces,colors=mesh(p)
        built=time.perf_counter_ns()-started
        submit_start=time.perf_counter_ns()
        if changed:self.poly.set_verts(faces);self.poly.set_facecolor(colors)
        cam=self.cameras[p['angle']];native=np.array(cam['clip']);m=np.array(cam['native'])
        m[0]=(W*.5/self.unit[0])*native[0]+((W*.5-self.origin[0])/self.unit[0])*native[3]
        m[1]=(H*.5/self.unit[1])*native[1]+((H*.5-self.origin[1])/self.unit[1])*native[3];self.matrix=m
        self.canvas.draw();submitted=time.perf_counter_ns()-submit_start;complete=time.perf_counter_ns()-started
        self.previous=p.copy()
        return dict(build_ns=built,submit_ns=submitted,gpu_wait_ns=0,complete_ns=complete,geometry_upload_bytes=0,camera_upload_bytes=0)
    def interactive(self):
        import tkinter as tk
        self.p=reference();self.play=False;self.last=time.perf_counter();self.down=None
        controls=tk.Frame(self.root);controls.pack(side=tk.TOP,fill=tk.X)
        def change_a(value):self.p['a']=float(value);self.redraw()
        def change_k(value):self.p['k']=float(value);self.redraw()
        for label,low,high,value,fn in [('A',0,.95,.65,change_a),('k',.5,6,3.5,change_k)]:
            tk.Label(controls,text=label).pack(side=tk.LEFT);scale=tk.Scale(controls,from_=low,to=high,resolution=.01,orient=tk.HORIZONTAL,length=210);scale.set(value);scale.configure(command=fn);scale.pack(side=tk.LEFT)
        def toggle():self.play=not self.play;self.last=time.perf_counter()
        tk.Button(controls,text='播放 / 暂停',command=toggle).pack(side=tk.LEFT,padx=12)
        self.canvas.get_tk_widget().pack(fill=tk.BOTH,expand=True)
        self.canvas.mpl_connect('button_press_event',lambda e:setattr(self,'down',e.x))
        self.canvas.mpl_connect('button_release_event',lambda e:setattr(self,'down',None))
        def motion(e):
            if self.down is not None:self.p['angle']=int(np.clip(self.p['angle']+(e.x-self.down)*.3,0,180));self.down=e.x;self.redraw()
        self.canvas.mpl_connect('motion_notify_event',motion)
        def tick():
            now=time.perf_counter()
            if self.play:self.p['phase']+=(now-self.last)*.8;self.redraw()
            self.last=now;self.root.after(16,tick)
        self.redraw=lambda:self.draw(self.p)
        self.canvas.mpl_connect('resize_event',lambda e:self.resize())
        self.root.after(50,tick);self.root.after(20,self.redraw);self.root.mainloop()
    def resize(self):
        global W,H
        W,H=self.canvas.get_width_height(physical=True);self.canvas.draw()
        self.origin=self.ax.transData.transform([0,0]);self.unit=self.ax.transData.transform([1,1])-self.origin
if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('--window',action='store_true');args=parser.parse_args()
    engine=Engine(args.window)
    if args.window:engine.interactive()
    else:
        print('READY',flush=True)
        for line in sys.stdin:
            if line.strip()=='QUIT':break
            p=json.loads(line)
            if 'snapshot' in p:
                from PIL import Image
                Image.fromarray(np.asarray(engine.canvas.buffer_rgba())).save(ROOT/p['snapshot']);print('SNAPSHOT',flush=True)
            else:print(json.dumps(engine.draw(p)),flush=True)
