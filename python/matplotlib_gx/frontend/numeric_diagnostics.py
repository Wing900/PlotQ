"""Publish native operation statuses using the current NumPy error policy."""
import os
import warnings
import numpy as np

_ERRORS = ((1, 'divide', 'divide by zero'), (2, 'over', 'overflow'),
           (4, 'under', 'underflow'), (8, 'invalid', 'invalid value'))


def publish(events):
    """Publish ordered (operation, raw flags, locally ignored flags) declarations.

    Each operation snapshots policy before its first notification, matching NumPy.
    Callbacks receive the complete raw status even when some errors are ignored.
    An exception stops publication before the caller performs its next source step.
    """
    for operation, flags, ignored in events:
        if not flags:
            continue
        policy, callback = np.geterr(), np.geterrcall()
        for bit, key, description in _ERRORS:
            if not flags & bit or ignored & bit:
                continue
            mode = policy[key]
            message = f'{description} encountered in {operation}'
            if mode == 'ignore':
                continue
            if mode == 'warn':
                warnings.warn(message, RuntimeWarning, stacklevel=2)
            elif mode == 'raise':
                raise FloatingPointError(message)
            elif mode == 'call':
                if callback is None:
                    raise NameError(f'python callback specified for {description} (in  {operation}) but no function found.')
                callback(description, flags)
            elif mode == 'print':
                os.write(2, f'Warning: {message}\n'.encode())
            elif mode == 'log':
                if callback is None:
                    raise NameError(f'log specified for {description} (in {operation}) but no object with write method found.')
                callback.write(f'Warning: {message}\n')
