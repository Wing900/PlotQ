"""Independent official get_proj error-policy and axis-read ordering oracle."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib.figure import Figure

FIXTURE = Path(__file__).resolve().parents[1] / 'tests/fixtures/scale-stage-camera.json'


def execute(action):
    axes = Figure().add_subplot(projection='3d')
    axes.set_xscale('asinh', linear_width=1e300)
    axes.set_xlim(1e-300, 1e300)
    axes.set_ylim(1., 2.)
    axes.set_zlim(2., 5.)
    accepted = np.arange(16.).reshape(4, 4)
    inverse = accepted.copy()
    axes.M, axes.invM = accepted, inverse
    events = []
    previous = np.geterrcall()

    def callback(message, flags):
        events.append([message, flags, list(axes.get_ylim())])
        if action == 'mutate':
            axes.set_ylim(3., 9.)
        elif action == 'callback_raise':
            raise RuntimeError('camera stage stopped')

    result = None
    error = None
    try:
        with np.errstate(all='ignore', under='raise' if action == 'raise' else 'call'):
            np.seterrcall(callback)
            try:
                result = axes.get_proj().tolist()
            except Exception as failure:
                error = [type(failure).__name__, str(failure)]
    finally:
        np.seterrcall(previous)
    return dict(matrix=result, events=events, error=error,
                ylim=list(axes.get_ylim()), accepted=axes.M is accepted,
                inverse=axes.invM is inverse)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture', 'check'])
    args = parser.parse_args()
    actual = {action: execute(action) for action in ['observe', 'mutate', 'raise', 'callback_raise']}
    if args.mode == 'capture':
        FIXTURE.write_text(json.dumps(actual, indent=2) + '\n', encoding='utf-8', newline='\n')
    else:
        expected = json.loads(FIXTURE.read_text(encoding='utf-8'))
        for action, value in actual.items():
            matrix = value.pop('matrix')
            reference = expected[action].pop('matrix')
            assert value == expected[action], (action, value, expected[action])
            if matrix is None:
                assert reference is None
            else:
                np.testing.assert_allclose(matrix, reference, rtol=3e-12, atol=3e-12)
        print('4 standard camera policy/callback cases passed')


if __name__ == '__main__':
    main()
