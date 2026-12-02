"""Real-wheel scientific layout gate; reference generation is independent."""
from pathlib import Path
import json
import unittest
from unittest.mock import patch
import matplotlib as mpl
mpl.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt, font_manager


class NativeScientific(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def test_all_families_and_missing_metric_glyph_without_python_math_parser(self):
        reference=Path(__file__).parents[1]/'fixtures/scientific-fallback-oracle/bridge.json'
        rows=json.loads(reference.read_text(encoding='utf-8'))['cases']
        fig=plt.figure(figsize=(1,1))
        with patch('matplotlib._mathtext.Parser.parse',side_effect=AssertionError('Python math parser forbidden')):
            for index,row in enumerate(rows):
                with self.subTest(index=index,family=row['family'],config=row['config']), mpl.rc_context(row['config']):
                    fig.set_dpi(row['dpi'])
                    renderer=fig.canvas.get_renderer()
                    prop=font_manager.FontProperties(family='DejaVu Sans',size=row['size'],math_fontfamily=row['family'])
                    result=renderer.numeric_math(row['text'],prop)
                    self.assertEqual([result.width,result.height,result.depth],row['box'])
                    self.assertEqual(len(result.glyphs),len(row['glyphs']))
                    for actual,expected in zip(result.glyphs,row['glyphs']):
                        self.assertEqual(actual[2:4],tuple(expected[1:3]))
                        for a,b in zip((actual[1],actual[4],actual[5]),(expected[0],expected[3],expected[4])):
                            self.assertAlmostEqual(a,b,delta=2e-12)

    def test_policy_change_invalidates_outer_metrics_and_unchanged_policy_reuses_renderer(self):
        fig=plt.figure(figsize=(1,1),dpi=100)
        label=fig.text(.1,.1,r'$\mathdefault{1+2+3+4+5}$',math_fontfamily='custom')
        with mpl.rc_context({'mathtext.it':'DejaVu Sans:italic'}):
            first=fig.canvas.get_renderer()
            before=label.get_window_extent(first).width
            self.assertIs(first,fig.canvas.get_renderer())
        with mpl.rc_context({'mathtext.it':'cmmi10'}):
            changed=fig.canvas.get_renderer()
            self.assertIsNot(first,changed)
            after=label.get_window_extent(changed).width
            self.assertNotEqual(before,after)
            fresh=plt.figure(figsize=(1,1),dpi=100)
            other=fresh.text(.1,.1,label.get_text(),math_fontfamily='custom')
            self.assertEqual(after,other.get_window_extent(fresh.canvas.get_renderer()).width)


if __name__=='__main__':unittest.main()
