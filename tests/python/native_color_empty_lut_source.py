"""The same empty-LUT oracle through standard fixed-source methods."""
import unittest
import matplotlib
import native_color_empty_lut as checks


class StandardEmptyLut(checks.EmptyLut):
    def initialize(self,cmap,family):
        self.assertIn('+gx.',matplotlib.__version__)
        cmap._ensure_inited()
    def lookup(self,cmap,value,alpha,byte):return cmap._get_rgba_and_mask(value,alpha,byte)
    def update_extremes(self,cmap):cmap._update_lut_extremes()


if __name__ == '__main__':unittest.main()
