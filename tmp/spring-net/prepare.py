"""Package the temporary experiment as a single offline HTML, with original sources kept."""
from pathlib import Path

root = Path(__file__).resolve().parent
physics = (root / "physics.mjs").read_text(encoding="utf-8").replace("export ", "")
backend = (root / "webgl.mjs").read_text(encoding="utf-8").replace("export ", "")
scene = (root / "scene.mjs").read_text(encoding="utf-8").split("\n", 2)[2]
html = (root / "web.html").read_text(encoding="utf-8")
html = html.replace('<script type="module" src="scene.mjs"></script>',
                    '<script type="module">\n' + physics + backend + scene + '\n</script>')
(root / "web-standalone.html").write_text(html, encoding="utf-8")
print("Packaged web-standalone.html")
