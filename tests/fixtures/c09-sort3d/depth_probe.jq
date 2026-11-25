# One case per row: azim, reducer, optional reference depths, official order,
# flattened source points. A masked scatter still feeds its point to the GPU;
# only the visible subset is compared, using the upstream mask.
(.scatter[] | [.projection, .center, .azim, "scatter", ([.depths[] | if . == null then "mask" else tostring end] | join(",")), (.visible_order | join(",")), (.points | flatten | join(","))]),
(.faces[] | [.projection, .center, .azim, .mode, (.depths | join(",")), (.order | join(",")), (.vertices | flatten | join(","))]) | @tsv
