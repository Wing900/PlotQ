"""Publish native operation statuses using the current NumPy error policy."""
import os
import warnings
import numpy as np

_ERRORS = ((1, 'divide', 'divide by zero'), (2, 'over', 'overflow'),
           (4, 'under', 'underflow'), (8, 'invalid', 'invalid value'))


def local_policy(ignored_flags):
    """A source-local error context; callbacks observe it and exit restores it."""
    return np.errstate(**{key: 'ignore' for bit, key, _ in _ERRORS if ignored_flags & bit})


def publish(events, *, policy=None):
    """Publish ordered (operation, raw flags, locally ignored flags) declarations.

    Each operation snapshots policy before its first notification, matching NumPy.
    Callbacks receive the complete raw status even when some errors are ignored.
    An exception stops publication before the caller performs its next source step.
    For a source context spanning multiple operations, the caller can enclose all
    events in local_policy(mask) and use zero event-local masks inside that scope.
    """
    for operation, flags, ignored in events:
        if not flags:
            continue
        if ignored:
            with local_policy(ignored):
                selected = None if policy is None else dict(policy, **{
                    key: 'ignore' for bit, key, _ in _ERRORS if ignored & bit})
                _publish_operation(operation, flags, policy=selected)
        else:
            _publish_operation(operation, flags, policy=policy)


def _publish_operation(operation, flags, *, policy=None):
    policy = np.geterr() if policy is None else policy
    callback = np.geterrcall()
    for bit, key, description in _ERRORS:
        if not flags & bit:
            continue
        mode = policy[key]
        message = f'{description} encountered in {operation}'
        if mode == 'ignore':
            continue
        if mode == 'warn':
            warnings.warn(message, RuntimeWarning, stacklevel=3)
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
