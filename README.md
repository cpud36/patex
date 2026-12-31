Lossless syntax tree inspired by Rowan.

This crate focuses on (worst case) performance and memory usage.
Rowan separately allocated each node and token in an Arc-y pointer style.
We instead try to group multiple nodes in a single allocation.

See crate docs for details.
