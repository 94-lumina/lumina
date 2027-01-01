"""Copy sea-g2p's dictionary without the Thai and Indonesian tables.

Vietnamese reading does not use them, and they hold CC BY data that would need attribution.
The file format follows scripts/seap.py of sea-g2p (Apache License 2.0).
"""

import struct
from pathlib import Path

HEADER_V1, HEADER_V2 = 32, 48


def trim(source: Path, target: Path) -> None:
    data = source.read_bytes()
    assert data[:4] == b"SEAP", "not a sea-g2p dictionary"
    version, _, merged_count, common_count, offsets_at, merged_at, common_at = struct.unpack_from("<7I", data, 4)
    base = HEADER_V2 if version >= 2 else HEADER_V1

    strings: dict[bytes, int] = {}  # only those that the kept tables use

    def kept(string_id: int) -> int:
        start = base + struct.unpack_from("<I", data, offsets_at + 4 * string_id)[0]
        value = data[start : data.index(b"\x00", start)]
        return strings.setdefault(value, len(strings))

    def table(position: int, rows: int, columns: int) -> bytes:
        out = bytearray()
        for row in range(rows):
            ids = struct.unpack_from(f"<{columns}I", data, position + 4 * columns * row)
            out += struct.pack(f"<{columns}I", *map(kept, ids))
        return bytes(out)

    # The rows keep their order, so the binary search over the words still works.
    merged = table(merged_at, merged_count, 2)
    common = table(common_at, common_count, 3)

    pool, offsets = bytearray(), bytearray()
    for value in strings:
        offsets += struct.pack("<I", len(pool))
        pool += value + b"\x00"

    offsets_pos = HEADER_V2 + len(pool)
    merged_pos = offsets_pos + len(offsets)
    common_pos = merged_pos + len(merged)
    sections_pos = common_pos + len(common)
    header = b"SEAP" + struct.pack(
        "<7I2I8x", 2, len(strings), merged_count, common_count, offsets_pos, merged_pos, common_pos, 0, sections_pos
    )
    target.write_bytes(header + pool + offsets + merged + common)
