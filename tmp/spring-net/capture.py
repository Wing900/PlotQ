"""One requested visual comparison; isolated headless Edge, no existing browser session."""
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parent
edge = Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
with (root / 'capture.log').open('w') as log:
    subprocess.run([str(edge), '--headless=new', '--no-first-run', '--no-default-browser-check',
        '--disable-background-networking', '--force-device-scale-factor=1', '--hide-scrollbars',
        '--use-angle=d3d11', '--window-size=1440,1000', '--virtual-time-budget=1500',
        f'--user-data-dir={root / "edge-capture-profile"}', f'--screenshot={root / "webgl.png"}',
        (root / 'web-standalone.html').as_uri() + '?still=1'], stdout=log, stderr=log, timeout=45, check=True)
print(root / 'webgl.png')
