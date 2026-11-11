# Observer fence confirmation

This experiment confirms where the transient completion stall sits. A second
thread polls the same `wgpu::Device` while the main thread performs the normal
blocking fence wait. The observer records when the `on_submitted_work_done`
callback actually runs, how many poll iterations it completed, and the largest
gap between polls.

If the observer fires early and the main wait returns late, the delay is CPU
wake-up. If the observer also fires late while polling continuously, the delay
is in the fence completion signal itself.

## Protocol

- Five Release processes per workload (`small`, `dense`).
- 10 warmup frames, 40 measured frames per process.
- Slow frames are each process's slowest 10% by total time.
- Verification frames must match byte-for-byte across all processes.

Raw runs go to `output/YYYY-MM-DD/HHMMSS-observer-fence/`.

> **RETIRED 2026-11-11:** the `gx-gpu-offscreen` target and the CPU/lyon mesh pipeline were deleted. This analysis is historical; it cannot run against the current tree and does not validate the GPU line route.
