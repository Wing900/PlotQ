"""Raw numeric transport preserves dtype bits, source shape, and unary flags."""
import unittest
import numpy as np
from matplotlib_gx import _native


def original(function, values):
    events=[]
    previous=np.geterrcall()
    try:
        with np.errstate(all='call'):
            np.seterrcall(lambda message,flags:events.append(flags))
            result=function(values)
    finally:
        np.seterrcall(previous)
    flags=0
    for event in events: flags |= event
    return result,flags


class NumericArrays(unittest.TestCase):
    def compare(self, operation, function, values):
        expected,flags=original(function,values)
        result,event=_native.numeric_unary(values,operation)
        self.assertEqual(result.shape,expected.shape)
        self.assertEqual(result.dtype,expected.dtype)
        self.assertEqual(result.tobytes(),expected.tobytes())
        self.assertEqual(event,(operation,flags,0))

    def test_all_half_patterns_and_layouts(self):
        values=np.arange(65536,dtype=np.uint16).view(np.float16)
        for name,function in [('exp2',np.exp2),('sinh',np.sinh),('arcsinh',np.arcsinh)]:
            for array in [values,values[::-1],values.reshape(256,256).T,values.astype('>f2'),values[:0]]:
                self.compare(name,function,array)

    def test_single_double_storage_layouts_and_scalars(self):
        patterns={np.float32:[0,1,0x80000000,0x3f000000,0x7f7fffff,0x7f800000,0xff800000,0x7f800001,0x7fc01234],
                  np.float64:[0,1,0x8000000000000000,0x3fe0000000000000,0x7fefffffffffffff,0x7ff0000000000000,0xfff0000000000000,0x7ff0000000000001,0x7ff8000012345678]}
        for dtype,bits in patterns.items():
            values=np.array(bits,dtype='u4' if dtype==np.float32 else 'u8').view(dtype)
            for name,function in [('exp2',np.exp2),('sinh',np.sinh),('arcsinh',np.arcsinh)]:
                for array in [values,values[::-1],values.reshape(3,3).T,values.astype('>f4' if dtype==np.float32 else '>f8'),values[:0]]:
                    self.compare(name,function,array)
                for index in range(len(values)):
                    self.compare(name,function,values[index:index+1].reshape(()))

    def test_unaligned_storage_uses_safe_byte_transport(self):
        for dtype in ['f2','f4','f8']:
            data=np.ndarray((4,),dtype=dtype,buffer=bytearray(1+4*np.dtype(dtype).itemsize),offset=1)
            data[:]=[.25,2.,-3.,np.inf]
            self.assertFalse(data.flags.aligned)
            for name,function in [('exp2',np.exp2),('sinh',np.sinh),('arcsinh',np.arcsinh)]:
                self.compare(name,function,data)

    def test_endian_serializer_has_no_user_method_callback(self):
        class Declared(np.ndarray):
            def tobytes(self,*args,**kwargs):raise AssertionError('custom serializer')
        values=np.array([0x7c01,0x3c00],dtype='>u2').view('>f2').view(Declared)
        expected,flags=original(np.sinh,values.view(np.ndarray))
        result,event=_native.numeric_unary(values,'sinh')
        self.assertEqual(result.tobytes(),expected.tobytes())
        self.assertEqual(event,('sinh',flags,0))

    def test_unverified_operation_and_nonfloat_rejected(self):
        with self.assertRaisesRegex(ValueError,'unverified'):
            _native.numeric_unary(np.array([1.]),'log')
        for values in [np.array([1]),np.array([],dtype=np.int8)]:
            with self.assertRaisesRegex(ValueError,'floating ndarray'):
                _native.numeric_unary(values,'sinh')

if __name__=='__main__':unittest.main()
