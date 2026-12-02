"""Direct inverse declarations must not construct retired builtin solvers."""
from contextlib import ExitStack
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib import scale
from matplotlib_gx.frontend.scale_transforms import apply


class ScaleStages(unittest.TestCase):
    def test_inverse_declarations_read_existing_objects(self):
        transforms = [scale.InvertedLogTransform(3),
                      scale.InvertedSymmetricalLogTransform(10, 2, 1.4),
                      scale.InvertedAsinhTransform(3),
                      scale.LogisticTransform()]
        values = np.array([.2, .5, 2.])
        expected = [transform.transform(values) for transform in transforms]
        classes = [scale.LogTransform, scale.SymmetricalLogTransform,
                   scale.AsinhTransform, scale.LogitTransform]
        with ExitStack() as guards:
            for cls in classes:
                guards.enter_context(patch.object(cls, '__init__',
                    side_effect=AssertionError('retired forward constructor')))
            for transform, reference in zip(transforms, expected):
                np.testing.assert_allclose(apply(transform, values), reference, rtol=3e-14)


if __name__ == '__main__':
    unittest.main()
