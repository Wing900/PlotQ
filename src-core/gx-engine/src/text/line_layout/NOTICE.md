# Text layout attribution

The box solver adapts Matplotlib 3.11.2 `matplotlib/text.py`:
`Text._get_layout`, `_rotate_point`, `_ha_for_angle` and `_va_for_angle`.
Pinned source SHA-256:
`0e1f015d7843f27af6cbe909bbce36dc8f602fcf3ae07df6c3e33ae54caf0b9b`.

Copyright (c) 2012- Matplotlib Development Team; All Rights Reserved.
Copyright (c) 2002-2011 John D. Hunter; All Rights Reserved.

The full license is retained in
[LICENSE-matplotlib.txt](../../solve/axis/LICENSE-matplotlib.txt).

Changes: the Artist object and renderer callbacks become explicit measured
line inputs, font extents and alignment/rotation options. The existing
quarter-turn frontend domain is implemented; font loading and shape caching
remain in TextService. Output geometry and resident shape handles are owned
Rust values. Syntax preprocessing and automatic wrapping remain separate
frontend obligations; the solver does not parse arbitrary MathText or TeX.
