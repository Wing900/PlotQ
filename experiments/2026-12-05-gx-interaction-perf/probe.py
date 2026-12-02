"""Opt-in Python diagnostic overlay; product sources/native binary remain untouched.

Counts actual calls/elements at the PathCollection adapter NumPy boundary.
Returned array bytes describe observable payload, not allocator traffic; NumPy
internal allocations/copies remain UNKNOWN. Native counters retain frame scope.
"""
from collections import defaultdict
from functools import wraps
from time import perf_counter_ns
import numpy as np

class NumpyProxy:
    def __init__(self, target, probe, prefix='np'):
        self.target,self.probe,self.prefix=target,probe,prefix
    def __getattr__(self,name):
        value=getattr(self.target,name)
        if name=='ma': return NumpyProxy(value,self.probe,'np.ma')
        if name not in ('isfinite','asarray','any','all','array_equal','getmask','getmaskarray','getdata'):
            return value
        @wraps(value)
        def measured(*args,**kwargs):
            start=perf_counter_ns()
            result=value(*args,**kwargs)
            elapsed=perf_counter_ns()-start
            key=self.prefix+'.'+name
            self.probe.add(key+'.calls',1)
            self.probe.add(key+'.input_elements',sum(a.size for a in args if isinstance(a,np.ndarray)))
            self.probe.add(key+'.ns',elapsed)
            if isinstance(result,np.ndarray):
                self.probe.add(key+'.result_visible_bytes',result.nbytes)
                if name=='asarray' and args and isinstance(args[0],np.ndarray) and not np.shares_memory(result,args[0]):
                    self.probe.add(key+'.observable_copy_bytes',result.nbytes)
            return result
        return measured

class Probe:
    def __init__(self):
        from matplotlib_gx.frontend.artists import pathcollection as pc
        from matplotlib.collections import PathCollection
        self.context='other'; self.artists={}; self.data=defaultdict(int)
        pc.np=NumpyProxy(np,self)
        original_profile=pc.profile
        @wraps(original_profile)
        def profile(artist,*args,**kwargs):
            previous=self.context; self.context=self.artists.get(id(artist),'other')
            start=perf_counter_ns()
            try: return original_profile(artist,*args,**kwargs)
            finally:
                self.add('profile.calls',1); self.add('profile.ns',perf_counter_ns()-start)
                self.context=previous
        pc.profile=profile
        from matplotlib_gx.frontend import semantics
        semantics.collection_profile=profile
        original_sync=pc._ScatterAdapter.sync
        @wraps(original_sync)
        def sync(adapter,*args,**kwargs):
            previous=self.context; self.context=self.artists.get(id(adapter._artist),'other')
            start=perf_counter_ns()
            try: return original_sync(adapter,*args,**kwargs)
            finally:
                self.add('sync.calls',1); self.add('sync.ns',perf_counter_ns()-start)
                self.context=previous
        pc._ScatterAdapter.sync=sync
        for name in ('get_offsets','get_sizes','get_facecolors','get_edgecolors','get_linewidths','get_array','update_scalarmappable','to_rgba'):
            original=getattr(PathCollection,name)
            def wrap(method,method_name):
                @wraps(method)
                def call(artist,*args,**kwargs):
                    previous=self.context; self.context=self.artists.get(id(artist),'other')
                    start=perf_counter_ns()
                    try:
                        result=method(artist,*args,**kwargs)
                        self.add(method_name+'.calls',1)
                        if method_name=='to_rgba' and args:
                            self.add(method_name+'.input_elements',np.size(args[0]))
                        if isinstance(result,np.ndarray): self.add(method_name+'.returned_elements',result.size)
                        return result
                    finally:
                        self.add(method_name+'.ns',perf_counter_ns()-start); self.context=previous
                return call
            setattr(PathCollection,name,wrap(original,name))
    def bind(self,scene):
        self.artists={id(scene.background):'background',id(scene.control):'control'}
    def reset(self): self.data.clear()
    def add(self,key,value): self.data[self.context+'.'+key]+=value
    def snapshot(self): return dict(self.data)
