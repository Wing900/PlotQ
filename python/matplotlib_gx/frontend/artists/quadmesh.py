"""Official QuadMesh arrays to bulk Rust-owned fills; no Python cell loop."""
import numpy as np
from matplotlib.collections import QuadMesh
from ... import _native
from ..errors import UnsupportedProfileError
from ..scalar_colors import mapping_owner, update_scalarmappable
from .axesimage import ranges


def profile(artist):
    def fail(message):raise UnsupportedProfileError('GX QuadMesh: '+message)
    if type(artist)is not QuadMesh:fail('requires exact QuadMesh')
    if artist._shading!='flat':fail('Gouraud interpolation is not implemented')
    if artist.get_snap()is None:fail('automatic snap=None unsupported; select standard snap=True/False')
    coordinates=artist.get_coordinates()
    if np.ma.isMaskedArray(coordinates)and np.any(np.ma.getmaskarray(coordinates)):fail('masked coordinates require pcolor/PolyQuadMesh')
    # Rasterized affects vector export only. GX's Surface and RGBA outputs are
    # already raster, including the flag set automatically by Colorbar solids.
    if artist.get_hatch()or artist.get_path_effects()or artist.get_agg_filter()or artist.get_sketch_params():fail('hatch/effects/filter/sketch unsupported')
    if np.any(artist.get_offsets()!=0)or len(artist.get_transforms()):fail('offsets/per-cell transforms unsupported')
    transform=artist.get_offset_transform()
    if not transform.is_affine or not np.array_equal(transform.get_affine().get_matrix(),np.eye(3)):fail('offset transform unsupported')
    edges=artist.get_edgecolors()
    if len(edges)and np.any(edges[:,3]>0)and np.any(artist.get_linewidths()>0):fail('visible QuadMesh edges unsupported; pcolor supports opaque solid edges')
    if not hasattr(_native,'RenderGrid'):fail('requires a grid-enabled render wheel')


class _GridAdapter:
    def __init__(self,artist,fills):
        self.artist,self.fills=artist,fills
        self.native=self.coordinates=self.array=self.color_key=None
        self.closed=False

    def sync(self):
        if self.closed:raise RuntimeError('GX grid adapter closed')
        profile(self.artist)
        coordinates=self.artist.get_coordinates()
        array=self.artist.get_array()
        color_changed=self.native is None or self.artist.stale or array is not self.array
        if color_changed:
            update_scalarmappable(self.artist)
            owner=mapping_owner(self.artist)
            if owner is not None or array is None:
                color_key=(id(owner),id(self.artist._facecolors))
                colors=(np.asarray(self.artist.get_facecolors(),dtype=np.float64)
                        if color_key!=self.color_key else None)
            else:
                # Custom callbacks may mutate and return their same buffer.
                colors=np.asarray(self.artist.get_facecolors(),dtype=np.float64)
                color_key=colors.tobytes()
        else:
            colors=None;color_key=self.color_key
        matrix=self.artist.get_transform().get_affine().get_matrix()
        # Official PathSnapper works in top-left display coordinates and uses
        # floor(v+.5); inverted Y changes which side receives an exact half tie.
        height=self.artist.figure.canvas.get_width_height(physical=True)[1]
        snap=(float(matrix[0,0]),-float(matrix[1,1]),float(matrix[0,2]),float(height-matrix[1,2]))if bool(self.artist.get_snap())else None
        if self.native is None:
            self.native=_native.RenderGrid(self.fills,np.asarray(coordinates,dtype=np.float64),colors,snap)
        else:
            changes={}
            if coordinates is not self.coordinates:changes['coordinates']=np.asarray(coordinates,dtype=np.float64)
            if color_key!=self.color_key:changes['facecolors']=colors
            self.native.sync(self.fills,snap_transform=snap,**changes)
        self.coordinates,self.array,self.color_key=coordinates,array,color_key
        return self.native.info()['id']

    def close(self):
        if self.closed:return
        if self.native is not None:self.native.close(self.fills)
        self.native=self.coordinates=self.array=self.artist=self.fills=None;self.closed=True
