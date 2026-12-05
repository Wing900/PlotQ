from pathlib import Path
import base64
import gzip
import json
import zipfile

dist = Path(__file__).resolve().parent / 'dist'
binding = (dist / 'waves.js').read_text(encoding='utf-8')
application = (dist / 'app.js').read_text(encoding='utf-8')
wasm = (dist / 'waves_bg.wasm').read_bytes()
inline = 'const bindingSource = atob(' + json.dumps(base64.b64encode(binding.encode()).decode()) + ');\n'
inline += 'const wasmBytes = Uint8Array.from(atob(' + json.dumps(base64.b64encode(wasm).decode()) + '), c => c.charCodeAt(0));\n'
inline += 'const bindingUrl = URL.createObjectURL(new Blob([bindingSource], {type:"text/javascript"}));\n'
inline += 'const embeddedBindings = await import(bindingUrl);\n'
inline += application.replace("await import('./waves.js')", 'embeddedBindings').replace('await init();', 'await init({ module_or_path: wasmBytes });')
html = (dist / 'index.html').read_text(encoding='utf-8').replace('<script type="module" src="./app.js"></script>', '<script type="module">\n' + inline + '\n</script>')
root = Path(__file__).resolve().parents[2]
licenses = [root / 'src-core/plotq/assets/LICENSE_DEJAVU.txt', root / 'src-core/plotq-core/src/render/primitives/stroke/LICENSE-pygfx.txt']
notices = '\n'.join(path.read_text(encoding='utf-8') for path in licenses)
html = html.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<!-- Third-party notices\n' + notices + '\n-->')
(dist / 'PlotQ-Waves.html').write_text(html, encoding='utf-8')
files = ['index.html', 'app.js', 'waves.js', 'waves_bg.wasm']
sizes = {name: (dist / name).stat().st_size for name in files}
sizes['website_raw_bytes'] = sum(sizes.values())
sizes['website_gzip_bytes'] = sum(len(gzip.compress((dist / name).read_bytes(), compresslevel=9, mtime=0)) for name in files)
sizes['single_html_bytes'] = (dist / 'PlotQ-Waves.html').stat().st_size
sizes['single_html_gzip_bytes'] = len(gzip.compress((dist / 'PlotQ-Waves.html').read_bytes(), compresslevel=9, mtime=0))
with zipfile.ZipFile(dist / 'PlotQ-Waves-html.zip', 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as package:
    package.write(dist / 'PlotQ-Waves.html', 'PlotQ-Waves.html')
    package.write(licenses[0], 'DejaVu-LICENSE.txt')
    package.write(licenses[1], 'pygfx-LICENSE.txt')
sizes['single_html_zip_bytes'] = (dist / 'PlotQ-Waves-html.zip').stat().st_size
(dist / 'sizes.json').write_text(json.dumps(sizes, indent=2), encoding='utf-8')
print(json.dumps(sizes, indent=2))
