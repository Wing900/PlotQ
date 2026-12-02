"""Restricted scientific vectors from the shared native text service."""
from collections import namedtuple
import hashlib
from pathlib import Path
import matplotlib as mpl
from matplotlib import font_manager
from .errors import UnsupportedProfileError

VectorParse = namedtuple("VectorParse", "width height depth glyphs rects")


def declarations(identity_cache):
    """Resolve configuration to font identities; native code owns all metrics.

    The cache stores file identity records only, never font bytes or layouts.
    Changes to file stat or rc font mapping are observed on configuration.
    """
    records, by_path = [], {}

    def face(spec):
        path = font_manager.findfont(spec)
        stat = Path(path).stat()
        stamp = (stat.st_size, stat.st_mtime_ns)
        cached = identity_cache.get(path)
        if cached is None or cached[0] != stamp:
            prop = font_manager.FontProperties(fname=path)
            cached = (stamp, (prop.get_name(), path,
                             hashlib.sha256(Path(path).read_bytes()).hexdigest(), 0, 400))
            identity_cache[path] = cached
        if path not in by_path:
            records.append(cached[1])
            by_path[path] = len(records)  # Native primary occupies position 0.
        return by_path[path]

    sans = face('DejaVu Sans:italic')
    serif = face('DejaVu Serif:italic')
    custom = face(mpl.rcParams['mathtext.it'])
    chains = {'dejavusans': [(sans, ord('m'))],
              'dejavuserif': [(serif, ord('m'))],
              'cm': [], 'stix': [], 'stixsans': [],
              'custom': [(custom, ord('m'))]}
    fallback = mpl.rcParams['mathtext.fallback']
    if fallback == 'cm':
        chains['custom'].append((face('cmmi10'), ord('m')))
    elif fallback == 'stix':
        chains['custom'].append((face('STIXGeneral'), ord('m')))
    elif fallback == 'stixsans':
        # Pinned STIX virtual-font table entries for the metric character m.
        default = mpl.rcParams['mathtext.default']
        spec, code = {'it': ('STIXGeneral:italic', 0x1d62e),
                      'normal': ('STIXGeneral:italic', 0x1d62e),
                      'bf': ('STIXGeneral:weight=bold', 0x1d5fa),
                      'bfit': ('STIXGeneral:italic:weight=bold', 0x1d48e)}.get(
                          default, ('STIXGeneral', 0x1d5c6))
        chains['custom'].append((face(spec), code))
    else:
        roman = face(mpl.rcParams['mathtext.rm'])
        chains['custom'].extend([(roman, 0xa4), (roman, 0)])
    return records, chains


def layout(text, prop, native, quad_chains):
    family = prop.get_math_fontfamily()
    try:
        width, height, depth, glyphs = native.measure_scientific(
            text, prop.get_size_in_points(), family, quad_chains[family])
    except (ValueError, KeyError) as error:
        raise UnsupportedProfileError(f"GX numeric scientific layout: {error}") from error
    # Compatibility record for the existing vector consumer. It only reads
    # size/codepoint/origin; glyph resources stay in the native TextService.
    return VectorParse(width, height, depth,
                       [(None, size, code, glyph, x, y)
                        for code, glyph, size, x, y in glyphs], [])
