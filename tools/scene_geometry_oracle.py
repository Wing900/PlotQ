"""Freeze the committed Python scene adapter before its native geometry cutover."""
import argparse
import ast
import hashlib
import json
from pathlib import Path
import subprocess
import struct
from types import SimpleNamespace
import warnings
import numpy as np
from matplotlib.transforms import IdentityTransform

SOURCE_COMMIT='b1fc2c9'
ROOT=Path(__file__).resolve().parents[1]

_error_namespace={}
exec(compile(subprocess.check_output(['git','show',SOURCE_COMMIT+':python/matplotlib_gx/frontend/errors.py'],cwd=ROOT).decode('utf-8'),'frozen-scene-errors','exec'),_error_namespace)
UnsupportedProfileError=_error_namespace['UnsupportedProfileError']

class SurfaceArtist:
    def __init__(self, faces, invalid):
        self._faces=faces;self._invalid_vertices=invalid;self._facecolor3d=np.array([[.2,.3,.4,1.]])
        self._edgecolor3d=np.empty((0,4));self._codes3d=None;self.stale=True
        self.axes=SimpleNamespace(transData=IdentityTransform())
    def get_clip_on(self):return True
    def get_antialiaseds(self):return [True]
    def get_transform(self):return self.axes.transData
    def get_path_effects(self):return []
    def get_sketch_params(self):return None
    def get_hatch(self):return None
    def get_clip_path(self):return None
    def get_array(self):return None
    def get_linewidths(self):return [0.]


def reference():
    namespace=dict(np=np,UnsupportedProfileError=UnsupportedProfileError,Unsupported=UnsupportedProfileError,
                   IdentityTransform=IdentityTransform,CollectionSnapshot=lambda xyz,color,indices=None:SimpleNamespace(xyz=xyz,color=color,indices=indices))
    hashes={}
    for name,symbols in [('lines',{'_coordinates'}),('collections',{'_common','_color','prepare_surface'})]:
        path='python/matplotlib_gx/frontend/scene3d/'+name+'.py'
        data=subprocess.check_output(['git','show',SOURCE_COMMIT+':'+path],cwd=ROOT)
        hashes[path]=hashlib.sha256(data).hexdigest()
        tree=ast.parse(data.decode('utf-8'));tree.body=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name in symbols]
        exec(compile(tree,path,'exec'),namespace)
    return namespace,hashes


def coordinate_inputs(spec):
    dtype=spec['dtype'];n=spec['n']
    sources=[np.arange(n,dtype=np.float64)+i for i in range(3)]
    if spec['case']=='unequal':sources[2]=np.arange(n+1,dtype=float)
    if spec['case'] in ('nan','inf') and n:sources[0][0]=np.nan if spec['case']=='nan' else np.inf
    output=[]
    for i,data in enumerate(sources):
        data=data.astype(dtype)
        if spec['case']=='reverse':data=data[::-1]
        if spec['case']=='unaligned':
            shifted=np.ndarray(data.shape,dtype=data.dtype,buffer=bytearray(data.nbytes+1),offset=1);shifted[:]=data;data=shifted
        if spec['case'] in ('masked','masked_clear'):
            mask=np.zeros(data.shape,dtype=bool)
            if spec['case']=='masked' and i==0 and n:mask[0]=True
            data=np.ma.array(data,mask=mask)
        output.append(data)
    return tuple(output)


def surface_inputs(spec):
    n,k=spec['n'],spec['k'];faces=np.arange(n*k*3,dtype=float).reshape(n,k,3)/8
    invalid=np.zeros((n,k),dtype=bool)
    if spec['case'] in ('padding','hole','masked_nan') and k:
        invalid[:,-1]=True
    if spec['case']=='hole' and k>2:invalid[:,1]=True
    if spec['case'] in ('nan','masked_nan') and n and k:faces[0,-1,1]=np.nan
    if spec['case']=='inf' and n and k:faces[0,0,0]=np.inf
    if spec['case']=='scalar_false':invalid=np.array(False)
    if spec['case']=='scalar_true':invalid=np.array(True)
    if spec['case']=='row_mask':invalid=invalid[:1] if n else np.zeros((1,k),dtype=bool)
    if spec['case']=='column_mask':invalid=np.zeros((n,1),dtype=bool)
    return SurfaceArtist(faces.astype(spec['dtype']),invalid)


def outcome(call, surface=False):
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter('always')
        try:
            result=call();xyz=result.xyz if surface else result
            out=dict(xyz=xyz.tobytes().hex(),shape=list(xyz.shape),readonly=not xyz.flags.writeable)
            if surface:out.update(indices=result.indices.tobytes().hex(),indices_dtype=str(result.indices.dtype),indices_readonly=not result.indices.flags.writeable)
        except Exception as error:out=dict(error=type(error).__name__,message=str(error))
        out['warnings']=[[type(w.message).__name__,str(w.message)] for w in caught]
    return out


def rust_surface_references(rows):
    def numbers(points):
        return '&['+','.join('['+','.join('f64::from_bits(0x'+struct.pack('<d',float(v))[::-1].hex()+')' for v in point)+']' for point in points)+']'
    cases=[]
    for row in rows:
        if row['kind']!='surface':continue
        artist=surface_inputs(row['spec']);faces=np.asarray(artist._faces,dtype=np.float64)
        mask=np.asarray(artist._invalid_vertices,dtype=bool)
        expected=row['expected']
        if 'error' in expected:
            if 'finite vertices' in expected['message']:answer='Err(Error::NonFinite)'
            elif 'contiguous polygon' in expected['message']:answer='Err(Error::Perimeter)'
            else:raise AssertionError(expected)
        else:
            xyz=np.frombuffer(bytes.fromhex(expected['xyz']),dtype='<f8').reshape(-1,3)
            indices=np.frombuffer(bytes.fromhex(expected['indices']),dtype='<u4')
            answer='Ok(('+numbers(xyz)+', &['+','.join(map(str,indices.tolist()))+']))'
        cases.append('SurfaceCase { shape: ['+str(faces.shape[0])+','+str(faces.shape[1])+'], faces: '+numbers(faces.reshape(-1,3))+', invalid: &['+','.join(str(bool(v)).lower() for v in mask.reshape(-1))+'], mask_shape: &['+','.join(map(str,mask.shape))+'], expected: '+answer+' },')
    data=('&[\n'+'\n'.join(cases)+'\n]\n').encode()
    path=ROOT/'src-core/gx-engine/src/geometry/scene3d_reference.rs';path.write_bytes(data)
    return dict(path=str(path.relative_to(ROOT)),cases=len(cases),sha256=hashlib.sha256(data).hexdigest())


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--fixture',type=Path,required=True);args=p.parse_args()
    ref,hashes=reference();rows=[]
    for dtype in ['float16','float32','float64','>f8','int32','uint64']:
        for n in [0,1,3,7]:
            for case in ['ordinary','unequal','reverse','unaligned','nan','inf','masked','masked_clear']:
                if case in ['nan','inf'] and np.dtype(dtype).kind!='f':continue
                spec=dict(dtype=dtype,n=n,case=case)
                rows.append(dict(kind='coordinates',spec=spec,expected=outcome(lambda:ref['_coordinates'](coordinate_inputs(spec)))))
    for dtype in ['float32','float64','>f8']:
        for n,k in [(0,0),(0,4),(1,0),(1,1),(1,2),(1,3),(2,4),(3,5)]:
            for case in ['ordinary','padding','hole','nan','inf','masked_nan','scalar_false','scalar_true','row_mask','column_mask']:
                spec=dict(dtype=dtype,n=n,k=k,case=case)
                rows.append(dict(kind='surface',spec=spec,expected=outcome(lambda:ref['prepare_surface'](surface_inputs(spec)),True)))
    args.fixture.write_text(json.dumps(dict(source_commit=SOURCE_COMMIT,source_hashes=hashes,rust_reference=rust_surface_references(rows),cases=rows),indent=2)+'\n',encoding='utf-8',newline='\n')
    print('captured',len(rows))


if __name__=='__main__':main()
