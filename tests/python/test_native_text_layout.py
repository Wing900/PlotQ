"""Real-wheel native line composition against official Text._get_layout."""
import itertools
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib as mpl
mpl.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib_gx.frontend.text_layout import TextLayoutProduct
from matplotlib_gx.frontend.semantics import _text


class NativeTextLayout(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def test_mixed_lines_alignments_and_turns_match_official_layout(self):
        fig=plt.figure(figsize=(2,2),dpi=123.4)
        label=fig.text(.5,.5,'',fontsize=10.1,math_fontfamily='dejavuserif')
        renderer=fig.canvas.get_renderer()
        texts=['','Hello','Wide\n\nGoodbye',r'\$1',
               '$\\mathdefault{1.2\\times10^{-3}}$\nplain\n$\\mathdefault{10^{2}}$']
        matrix=itertools.product([0,90,180,270],['left','center','right'],
            ['top','bottom','center','baseline','center_baseline'],
            ['left','center','right'],['default','anchor','xtick','ytick'],['normal',.75,1.8])
        with patch('matplotlib._mathtext.Parser.parse',side_effect=AssertionError('Python MathText forbidden')):
            for index,(angle,ha,va,malign,mode,spacing) in enumerate(matrix):
                label.set(text=texts[index%len(texts)],rotation=angle,horizontalalignment=ha,
                          verticalalignment=va,multialignment=malign,rotation_mode=mode,linespacing=spacing)
                expected=label._get_layout(renderer)
                actual=renderer.layout_text(label)
                with self.subTest(index=index,text=label.get_text()):
                    np.testing.assert_allclose(actual.bbox.bounds,expected[0].bounds,rtol=0,atol=2e-12)
                    self.assertEqual(len(actual.info),len(expected[1]))
                    for a,b in zip(actual.info,expected[1]):
                        self.assertEqual(a[0],b[0])
                        np.testing.assert_allclose([*a[1],*a[2]],[*b[1],*b[2]],rtol=0,atol=2e-12)
                    np.testing.assert_allclose(actual.text_box,expected[2],rtol=0,atol=2e-12)

    def test_drawing_uses_native_composition_and_matches_old_pixels(self):
        fig=plt.figure(figsize=(3,3),dpi=100)
        artists=[]
        for index,angle in enumerate([0,90,180,270]):
            artists.append(fig.text(.25+.5*(index%2),.25+.5*(index//2),
                'plain\n$\\mathdefault{1.2\\times10^{-3}}$',fontsize=10,
                rotation=angle,ha='center',va='center',math_fontfamily='custom'))
        renderer=fig.canvas.get_renderer()
        with patch.object(artists[0],'_get_layout',side_effect=AssertionError('draw extraction must be native')):
            self.assertTrue(_text(artists[0],renderer))
        fig.canvas.draw()
        actual=fig.canvas.buffer_rgba().copy()

        def official(artist):
            bbox,info,text_box=artist._get_layout(renderer)
            scientific=[]
            for line,_,_ in info:
                clean,math=artist._preprocess_math(line)
                scientific.append(renderer.numeric_math(clean,artist.get_fontproperties()) if math else None)
            return TextLayoutProduct(bbox,info,text_box,scientific)

        with patch.object(renderer,'layout_text',side_effect=official):
            fig.canvas.draw()
            np.testing.assert_array_equal(actual,fig.canvas.buffer_rgba())


if __name__=='__main__':unittest.main()
