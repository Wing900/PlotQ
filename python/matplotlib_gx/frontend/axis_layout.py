"""Axis state publication through the statically assembled source facade."""


def prepare_axis(axis, renderer):
    ticks = axis._update_ticks()
    boxes1, boxes2 = axis._get_ticklabel_bboxes(ticks, renderer)
    axis._update_label_position(renderer)
    axis._update_offset_text_position(boxes1, boxes2)
    axis.offsetText.set_text(axis.major.formatter.get_offset())
    return ticks
