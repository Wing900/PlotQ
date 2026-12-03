"""Verified unary loop selection from pinned NumPy process metadata.

The dtype describes resolved loop storage, after integer input promotion.
This module declares source execution modes; it holds no numeric result cache.
"""
import numpy as np


def unary_source_mode(operation, dtype):
    dtype = np.dtype(dtype)
    if operation not in ('log', 'log2', 'log10', 'exp2', 'sinh', 'arcsinh'):
        raise ValueError(f'unverified native unary operation: {operation}')
    if operation == 'log' and dtype.kind == 'f' and dtype.itemsize == 4:
        source = np._core._multiarray_umath.__cpu_targets_info__['log']['ff']['current']
        if source == 'X86_V3':
            return 'numpy_fma32'
        if source != 'baseline(X86_V2)':
            raise RuntimeError(f'unverified binary32 logarithm source loop: {source}')
    return 'system'
