"""Experimental PlotQ package with an opt-in offscreen Matplotlib backend.

Importing this namespace neither initializes GPU resources nor changes backend
selection. Render-enabled wheels expose ``module://plotq.frontend.backend``;
CPU-only wheels retain the private owned line snapshot ABI.
"""
