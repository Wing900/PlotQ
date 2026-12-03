"""Segmented LUT source scheduling over resident typed native arrays."""
import numpy as np
from . import _native
from .frontend.numeric_diagnostics import publish


def _values(value):
    return _native.ColorTable.lut_values(value)


def _operand(owner, value):
    if type(value) in (int, float, bool):
        value, event = owner.weak_operand(value)
        publish([event])
    return _values(np.asarray(value))


def _object_operands(*values):
    if not any(value.object_dtype() for value in values):
        return values
    result = []
    for value in values:
        if not value.object_dtype():
            value = _native.ColorTable.lut_objects(value)
            publish([value.event()])
        result.append(value)
    return result


def _binary(left, right, operation):
    policy, buffer_size = np.geterr(), np.getbufsize()
    left, right = _object_operands(left, right)
    operands = [left, right]
    for index in range(2):
        status, converted = operands[index].prepare_operand(operands[1-index], operation, buffer_size)
        if status < 0:
            break
        if converted is not None:
            publish([converted.event()])
            operands[index] = converted
    left, right = operands
    result = left.power(right) if operation == 'power' else left.binary(right, operation)
    publish([result.event()], policy=policy)
    return result


def _positions(count, gamma):
    import operator
    count = operator.index(count)
    if count < 0:
        raise ValueError(f'Number of samples, {count}, must be non-negative.')
    values = _native.ColorTable.lut_positions(count)
    return _binary(values, _operand(values, gamma), 'power')


def _callback_values(value):
    # Preserve an external conversion protocol's requested float dtype.
    if type(value) not in (np.ndarray, np.ma.MaskedArray, list, tuple, int, float, bool) and not isinstance(value, np.generic):
        declared = np.array(value, dtype=float)
    elif type(value) in (np.ndarray, np.ma.MaskedArray) or isinstance(value, np.generic):
        declared = np.asarray(value)
        if declared.dtype.kind == 'c':
            # Capture metadata while leaving values live during the warning callback.
            declared = declared.view()
            import warnings
            warnings.warn('Casting complex values to real discards the imaginary part', np.exceptions.ComplexWarning)
            result = _values(np.array(declared))
            publish([result.cast_double(warn=False)])
            return result
        if declared.dtype.kind not in 'biuf':
            declared = np.array(value, dtype=float)
    else:
        declared = np.array(value)
        if declared.dtype.kind not in 'biuf':
            # Python element parsing retains its standard conversion errors.
            declared = np.array(value, dtype=float)
    result = _values(np.array(declared))
    publish([result.cast_double()])
    return result


def lookup_values(count, data, gamma=1.):
    if callable(data):
        positions = _positions(count, gamma)
        result = _callback_values(data(positions.query()))
        policy = np.geterr()
        publish([result.clip()], policy=policy)
        return result
    try:
        declared = np.array(data)
    except Exception as exc:
        raise TypeError('data must be convertible to an array') from exc
    from matplotlib import _api
    _api.check_shape((None, 3), data=declared)
    table = _values(declared)
    x, y0, y1 = (table.column(i) for i in range(3))
    x.endpoints()
    policy = np.geterr()
    differences = x.differences()
    publish([differences.event()], policy=policy)
    decreasing, status = differences.decreasing()
    publish([status])
    if decreasing:
        raise ValueError('data mapping points must have x in increasing order')
    if count == 1:
        result = y0.endpoint(True, True)
    else:
        x = _binary(x, _operand(x, count - 1), 'multiply')
        positions = _positions(count, gamma)
        positions = _binary(_operand(positions, count - 1), positions, 'multiply')
        search_x, search_positions = _object_operands(x, positions)
        indices = search_x.search(search_positions)
        numerator = _binary(positions.interior(), indices.take(x, True), 'subtract')
        denominator = _binary(indices.take(x, False), indices.take(x, True), 'subtract')
        distance = _binary(numerator, denominator, 'divide')
        delta = _binary(indices.take(y0, False), indices.take(y1, True), 'subtract')
        middle = _binary(_binary(distance, delta, 'multiply'), indices.take(y1, True), 'add')
        first, last = y1.endpoint(False, False), y0.endpoint(True, False)
        first, middle, last = _object_operands(first, middle, last)
        publish([first.promote_double()])
        publish([middle.promote_double()])
        publish([last.promote_double()])
        result = first.concatenate(middle, last)
    policy = np.geterr()
    publish([result.clip()], policy=policy)
    return result


def create_lookup_table(count, data, gamma=1.):
    result = lookup_values(count, data, gamma).query()
    return result[()] if result.ndim == 0 else result


def initialize(cmap, sentinels=None):
    builder = _native.ColorTable.segmented_builder(cmap.N, 1.)
    for index, name in enumerate(('red', 'green', 'blue', 'alpha')):
        if name == 'alpha' and name not in cmap._segmentdata:
            continue
        values = lookup_values(cmap.N, cmap._segmentdata[name], 1 if name == 'alpha' else cmap._gamma)
        builder.validate_channel_values(values)
        if values.object_dtype():
            values = values.as_float()
        publish([values.cast_double()])
        builder.channel_values(index, values)
    return builder.finish(sentinels)
