"""The scalar provider performs transport and enters the native arithmetic ABI."""
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib_gx import _native
from matplotlib_gx.frontend.numeric_scalar_stages import accepts, operation


class ScalarDispatchContract(unittest.TestCase):
    def test_native_arithmetic_without_public_numpy_operators(self):
        entries = [(np.float32(.5), 2.), (np.int8(100), np.uint8(200)),
                   (np.float64(3.), 1 + 2j), (1 + 2j, np.float64(3.))]
        with patch.object(_native, 'numeric_scalar_binary', wraps=_native.numeric_scalar_binary) as native, \
             patch.object(np, 'add', side_effect=AssertionError('host add')), \
             patch.object(np, 'subtract', side_effect=AssertionError('host subtract')), \
             patch.object(np, 'multiply', side_effect=AssertionError('host multiply')):
            for left, right in entries:
                for name in ('add', 'subtract', 'multiply'):
                    operation(left, right, name)
        self.assertEqual(native.call_count, 12)
        self.assertEqual({call.kwargs['loop_mode'] for call in native.call_args_list},
                         {'scalar', 'ufunc', 'python_complex'})

    def test_foreign_classification_does_not_invoke_properties(self):
        class Foreign:
            @property
            def dtype(self):
                raise AssertionError('classification invoked a foreign property')
        for value in (Foreign(), np.array(1.), [1.]):
            self.assertFalse(accepts(np.float64(1.), value))
            with self.assertRaisesRegex(TypeError, 'exact builtin numeric scalars'):
                operation(np.float64(1.), value, 'add')

    def test_weak_cast_failure_precedes_arithmetic(self):
        left = np.float16(1.)
        with np.errstate(over='raise'), \
             patch.object(_native, 'numeric_scalar_binary', wraps=_native.numeric_scalar_binary) as native:
            with self.assertRaisesRegex(FloatingPointError, 'overflow encountered in cast'):
                operation(left, 1e300, 'multiply')
            native.assert_not_called()


if __name__ == '__main__':
    unittest.main()
