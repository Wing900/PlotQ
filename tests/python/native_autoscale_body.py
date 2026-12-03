"""Native autoscale body replaces stage round trips while preserving diagnostics."""
import unittest
from unittest.mock import patch
import warnings

import numpy as np
from matplotlib.figure import Figure
from matplotlib_gx import facade_autoscale as provider
from matplotlib_gx.frontend.figure_authority import authority


class SessionTrace:
    def __init__(self, session):
        self.session = session
        self.operations = []

    def query_autoscale(self, declaration):
        self.operations.append(declaration['operation'])
        return self.session.query_autoscale(declaration)


def staged(axis, limits, minpos, margin, bounds, session):
    limited = provider.limit_range(axis, limits, minpos, session)
    values = provider.transformed_margin(axis, limited, margin, session)
    result = session.query_autoscale(dict(operation='clamp', limits=values, bounds=bounds))
    return [bounds[i] if result['replaced'][i] else values[i] for i in range(2)]


class AutoscaleBody(unittest.TestCase):
    def setup_axis(self, scale):
        figure = Figure()
        axes = figure.add_subplot()
        axes.set_xscale(scale)
        return axes.xaxis, authority(figure).session

    def test_all_builtin_scales_replace_three_round_trips(self):
        for scale, pair in [('linear', [-3., 7.]), ('log', [.1, 1e4]),
                            ('symlog', [-20., 30.]), ('asinh', [-20., 30.]),
                            ('logit', [.02, .98])]:
            axis, session = self.setup_axis(scale)
            for margin in (0., .05, -.1, np.float32(.1)):
                for sticky in ([None, None], [np.float32(pair[0]), np.float32(pair[1])]):
                    with self.subTest(scale=scale, margin=margin, sticky=sticky):
                        old = SessionTrace(session)
                        expected = staged(axis, pair, np.float64(.01), margin, sticky, old)
                        self.assertEqual(old.operations, ['limit', 'transform_margin', 'clamp'])
                        new = SessionTrace(session)
                        with (patch.object(provider, 'limit_range', side_effect=AssertionError('split limit')),
                              patch.object(provider, 'transformed_margin', side_effect=AssertionError('split margin'))):
                            actual = provider.finish_range(axis, pair, np.float64(.01), margin, sticky, new)
                        self.assertEqual(new.operations, ['solve_body'])
                        np.testing.assert_array_equal(np.asarray(actual).view(np.uint64),
                                                      np.asarray(expected).view(np.uint64))
                        self.assertEqual([type(v) for v in actual], [type(v) for v in expected])
                        for index, bound in enumerate(sticky):
                            if bound is not None and expected[index] is bound:
                                self.assertIs(actual[index], bound)

    def test_margin_events_and_raising_policy_match_stages(self):
        axis, session = self.setup_axis('linear')
        for pair, margin in [([-1e308, 1e308], .05), ([1., 2.], 1e308),
                             ([1e-310, 2e-310], 1e-10), ([1., 2.], float('nan'))]:
            for mode in ('ignore', 'warn', 'raise', 'call'):
                def evaluate(function):
                    events, error, result = [], None, None
                    def callback(message, flags):
                        events.append((message, flags, np.geterr()))
                        axis.axes._xmargin = .25
                    old_callback = np.seterrcall(callback)
                    try:
                        with np.errstate(all=mode), warnings.catch_warnings(record=True) as caught:
                            warnings.simplefilter('always')
                            try:
                                result = function(axis, pair, np.float64(.01), margin, [None, None], session)
                            except Exception as exc:
                                error = type(exc).__name__, str(exc)
                        return result, error, events, [(type(w.message).__name__, str(w.message)) for w in caught]
                    finally:
                        np.seterrcall(old_callback)
                with self.subTest(pair=pair, margin=margin, mode=mode):
                    old, new = evaluate(staged), evaluate(provider.finish_range)
                    self.assertEqual(old[1:], new[1:])
                    if old[0] is not None:
                        np.testing.assert_array_equal(np.asarray(old[0]).view(np.uint64),
                                                      np.asarray(new[0]).view(np.uint64))


if __name__ == '__main__':
    unittest.main(verbosity=2)
