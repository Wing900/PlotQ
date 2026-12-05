import subprocess,json
from pathlib import Path
ROOT=Path(__file__).resolve().parent
EDGE=r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
for phase in range(4):
    old=ROOT/f'svg-phase{phase}.png'
    archived=ROOT/f'svg-dom-lcd-phase{phase}.png'
    if not archived.exists():old.rename(archived)
    command=[EDGE,'--headless=new','--no-first-run','--no-default-browser-check',
        '--disable-background-networking','--force-device-scale-factor=1','--force-color-profile=srgb','--disable-lcd-text',
        '--window-size=1920,1080','--hide-scrollbars',f'--user-data-dir={ROOT / "edge-svg-profile"}',
        '--use-angle=d3d11','--virtual-time-budget=5000',f'--screenshot={ROOT / f"svg-phase{phase}.png"}',
        f'http://127.0.0.1:8741/svg-capture.html?phase={phase}&gray=1']
    with open(ROOT/f'svg-capture-phase{phase}.log','w') as log:
        subprocess.run(command,stdout=log,stderr=log,timeout=40,check=True)
    print((ROOT/f'svg-dom-phase{phase}.json').read_text(),flush=True)
