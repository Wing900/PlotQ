"""Restricted scientific vectors from the shared native text service."""
from dataclasses import dataclass
import matplotlib as mpl
from matplotlib import font_manager
from .errors import UnsupportedProfileError
from .font_declarations import identity

@dataclass(frozen=True)
class VectorParse:
    width: float
    height: float
    depth: float
    raw_glyphs: list
    rects: list
    font_generation: int

    @property
    def glyphs(self):
        """Compatibility view; drawing consumes the native records directly."""
        return [(None, size, code, glyph, x, y)
                for code, glyph, size, x, y, _face in self.raw_glyphs]


def declarations(identity_cache):
    """Resolve configuration to font identities; native code owns all metrics.

    The cache stores file identity records only, never font bytes or layouts.
    Changes to file stat or rc font mapping are observed on configuration.
    """
    records, by_path = [], {}

    def face(spec):
        path = font_manager.findfont(spec)
        record = identity(path, identity_cache)
        if path not in by_path:
            records.append(record)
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


def layout(text, prop, native, quad_chains, fonts=None):
    family = prop.get_math_fontfamily()
    try:
        width, height, depth, glyphs, rules, generation = native.measure_scientific(
            text, prop.get_size_in_points(), family, quad_chains[family], fonts)
    except (ValueError, KeyError) as error:
        raise UnsupportedProfileError(f"GX numeric scientific layout: {error}") from error
    return VectorParse(width, height, depth, glyphs, rules, generation)
