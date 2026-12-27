"""Generate portable, deterministic CP950 and Big5 name tables using Python codecs."""
from pathlib import Path
import struct

dest = Path(__file__).parent / "data" / "binary"
for encoding in ("cp950", "big5"):
    values = []
    for code in range(0x8000, 0x10000):
        try:
            char = code.to_bytes(2, "big").decode(encoding)
            value = ord(char) if len(char) == 1 else 0
        except UnicodeDecodeError:
            value = 0
        assert value <= 0xffff
        values.append(value)
    (dest / f"rrf_{encoding}.bin").write_bytes(struct.pack("<" + "H" * len(values), *values))
