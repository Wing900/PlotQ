import subprocess
from pathlib import Path
root=Path(__file__).resolve().parent
command=[r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe','--headless=new',
    '--no-first-run','--no-default-browser-check','--disable-background-networking',
    '--force-device-scale-factor=1','--force-color-profile=srgb','--window-size=1920,1080',
    f'--user-data-dir={root / "edge-profile"}','--use-angle=d3d11','--enable-webgl',
    '--ignore-gpu-blocklist','--virtual-time-budget=20000','--dump-dom',
    'http://127.0.0.1:8742/browser.html']
with open(root/'edge-capture.log','w',encoding='utf-8') as log:
    subprocess.run(command,stdout=log,stderr=log,timeout=60,check=True)
print('Browser capture completed',flush=True)
