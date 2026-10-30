# Compression Benchmark (600x800 E-Ink)

Measured via tools/stream-bench/bench.py (Python 3.15, no numpy). zlib used as proxy for LZ4 (lz4 module unavailable). Times in ms.

| content | format | orig bytes | RLE bytes | RLE ms | zlib bytes | zlib ms |
|---|---|---|---|---|---|---|
| text | 1-bit packed | 60000 | 3624 | 2.24 | 1027 | 2.70 |
| noise/image | 1-bit packed | 60000 | 60000 | 4.77 | 60026 | 0.67 |
| text | 4-bit packed | 240000 | 174544 | 15.75 | 89753 | 227.52 |
| noise/image | 4-bit packed | 240000 | 240000 | 18.76 | 240081 | 2.89 |

Delta (text1 changed): 1737 of 60000 bytes (2.9%). Tile updates useful for partial screen.

## Winner
zlib for text full frames (best ratio); RLE okay for simple text. For incremental updates use delta+RECT_UPDATE. 1-bit text compressed best. Recommend default 1-bit mode for text-heavy UI; zlib per-rect for full refreshes.
