# Static Matplotlib facade builder

`matplotlib_facade_build.py` assembles the pinned Matplotlib 3.11.2 source archive into a new source tree. It verifies the archive SHA-256 in `matplotlib_facade_upstream.json` and all four previously inventoried upstream files before any rewrite. No installed package is changed.

The initial recipe statically replaces `Axes3D.get_proj` and `Axes3D.set_box_aspect` executable bodies, preserving their signatures, decorators and API docstrings. AST verification requires the exact two-statement provider delegation and confirms the old method body is absent. Standard Artist classes, names and projection registration remain unchanged. `matplotlib_gx.facade` collects raw state and calls the same CPU Figure session used by FigureRenderer. No runtime method replacement, provider switch or Python numerical fallback is installed.

Assembly only:

```
python tools/matplotlib_facade_build.py --archive SOURCE/matplotlib-3.11.2.tar.gz --output NEW_SOURCE_TREE
```

Assembly plus an actual source wheel build:

```
python tools/matplotlib_facade_build.py --archive SOURCE/matplotlib-3.11.2.tar.gz --output NEW_SOURCE_TREE --wheel-dir WHEELS --python PYTHON312 --dependency-cache CACHE
```

The output and cache may live on a separate drive. The builder requires a new output directory. It uses `uv build`, the exact build constraints in `matplotlib_facade_build_requirements.txt`, fixed `SOURCE_DATE_EPOCH=1789142400`, and `SETUPTOOLS_SCM_PRETEND_VERSION_FOR_MATPLOTLIB=3.11.2+gx.1`. The wheel declares `matplotlib-gx == 0.1.0`. Upstream FreeType, HarfBuzz, libraqm, Qhull and SheenBidi sources are cached only after validating the hashes in the pinned upstream Meson wrap files; either configured upstream URL must produce those exact bytes. No compiled Matplotlib binaries are borrowed from an installed wheel.

`gx-facade-manifest.json` records upstream provenance, provider ABI, recipe/source hashes and, after a build, dependency hashes and wheel identity. This establishes reproducible source assembly and pinned build inputs. Two builds using the same compiler produced identical Python/source payloads but differing compiled extension hashes and RECORD entries. Byte-identical wheel reproduction is not achieved; both wheel identities are recorded, and compiler identity plus runtime validation remain required evidence.

The current static cutover is partial. Standard camera queries cover the five built-in linear/log/symlog/asinh/logit transforms and all three vertical axes with finite nondegenerate camera inputs. Custom/function scales need a native transform declaration protocol. Remaining inventory methods (navigation, general range setting, pane queries and event inversion) retain upstream implementations until their corresponding facade replacements land. The tool does not claim C7 acceptance or deletion of every obsolete helper yet.

Run `tests/python/native_camera_facade.py` in a separate environment containing the built product wheel and matching GX wheel. It verifies static method bodies, original Artist identity, queries before the first frame and 60 frozen official-oracle configurations. The official 3.11.2 installation remains an independent oracle and is never rewritten.
