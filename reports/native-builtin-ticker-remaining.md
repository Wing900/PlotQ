# C4/C7 builtin ticker support audit

The frontend validates LinearScale/LogScale but does not restrict Locator or
Formatter classes in `semantics`. Therefore an adapter accepting only the
currently migrated Auto/Scalar/Log families would narrow existing support.
The list below inventories public concrete classes in pinned Matplotlib
3.11.2 `ticker.py`. A class being listed means it needs an explicit migration
decision and support evidence; it does not claim every constructor/axis
combination currently yields a drawable frame.

| Locator family | Required explicit input/state and support checks |
| --- | --- |
| NullLocator | Empty output on major and minor axes |
| FixedLocator | Locations, optional nbins subsampling, zero preference |
| IndexLocator | Base, offset, data interval rather than view interval |
| LinearLocator | numticks, presets, nonsingular/view-limit behavior |
| MultipleLocator | Base, offset, outward ticks and rounding mode |
| MaxNLocator | nbins, steps, integer, symmetric, prune, min_n_ticks, classic mode |
| AutoLocator | Tick-space/axis-length dependency and MaxN defaults |
| AutoMinorLocator | Major locations, divisions/auto, linear/log warning behavior |
| LogLocator | Base, subs including auto/all, numticks, minimum positive data, classic mode, polar-specific branch if admitted |
| SymmetricalLogLocator | Transform or base/linthresh, subs, numticks; manually attachable to supported axes |
| AsinhLocator | Linear width, numticks, symthresh, base, subs; manually attachable to supported axes |
| LogitLocator | minor mode, nbins, open-domain behavior; manually attachable to supported axes |

The last three classes cannot be dismissed solely because their matching
Scale classes are excluded: users can attach a Locator to a Linear/Log axis.
Freeze actual admitted results and errors before deciding their native path.

| Formatter family | Required explicit input/state and support checks |
| --- | --- |
| NullFormatter | Empty strings |
| FixedFormatter | Positional labels, offset string, out-of-range positions |
| FuncFormatter | Callable and offset; existing Python callback support needs a separate ownership boundary |
| FormatStrFormatter | Python %-format grammar, precision/type/flags, minus policy |
| StrMethodFormatter | Python format grammar for x/pos, unicode-minus replacement |
| ScalarFormatter | Locations/view interval, offset, scientific thresholds, locale, useMathText/useLocale/usetex, rcParams |
| LogFormatter | Base, labelOnlyBase, minor_thresholds, linthresh, set_locs selection |
| LogFormatterExponent | Exponent representation and selection policy |
| LogFormatterMathtext | Math syntax and non-decade formatting |
| LogFormatterSciNotation | Scientific mantissa/exponent syntax and selection policy |
| LogitFormatter | Probability domain, minor labeling, overline, half notation, threshold/count |
| EngFormatter | Unit, places, separator, prefixes, offset, TeX/MathText options |
| PercentFormatter | xmax, decimals, symbol, is_latex, display-range precision |

Also audit `Axes.set_*ticklabels`, `Axis.set_*formatter` string/callable
coercion, subclass overrides, dates/units-supplied tickers, major/minor
combinations, inverted/degenerate intervals and mutating setters between
frames. `Ticker` and `TickHelper` are structural owners rather than concrete
numeric algorithms. A complete Python callback-elimination policy for user
subclasses is still an architectural decision; do not silently substitute a
builtin implementation for an override.

The original downstream text/math profile can reject some formatter strings
(for example unsupported MathText); preserve that existing boundary rather
than introducing a new class whitelist. Freeze independent scalar arrays,
label strings, offsets, warning/error behavior, then verify composed render
products. Builtin date tickers and unit converters require a separate audit
of the units boundary; this ticker.py inventory alone is not all Matplotlib
extensibility.

Native log budgets now have no implicit 1,000-tick rejection. MaxNLocator/AutoLocator and the basic locators now share that explicit,
configurable resource policy; linear Axes requests also accept positive bin
counts above the warning threshold. Remaining locator families must follow it; upstream `MAXTICKS` warnings do not authorize native domain reduction.
Avoid fixed undocumented caps; check arithmetic overflow and actual allocation
failure, and expose caller budgets separately from mathematical semantics.

Implementation status changes in parallel. This file is the support obligation
inventory, not a claim that all rows have been migrated or tested. C4 final
axis composition/layout and C7 frontend replacement remain incomplete.
