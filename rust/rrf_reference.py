"""Generate deterministic synthetic v5 recordings using the frozen Python reader."""
import dataclasses
import datetime
import json
import pathlib
import struct
import sys
import tempfile

ROOT = pathlib.Path(sys.argv[1]).resolve()
sys.path.insert(0, str(ROOT))
from rrf_reader import crypt_rrf, RRFReader
from rrf_damage_core import decode_act3, decode_skill2, decode_groundskill

DATE = datetime.datetime(2024, 2, 29, 23, 59, 58)
def record(rid, ms, data):
    return struct.pack("<iiH", rid, ms, len(data)) + crypt_rrf(DATE, data)
def meta(chunk_id, data):
    return struct.pack("<hi", chunk_id, len(data)) + data
def build(containers):
    blob = bytearray(352)
    blob[100:112] = bytes([5, 82, 82, 70]) + struct.pack("<hBBBBBB", DATE.year, DATE.month, DATE.day, 7, DATE.hour, DATE.minute, DATE.second)
    for index, (kind, data, size_override) in enumerate(containers):
        offset = len(blob)
        struct.pack_into("<Hii", blob, 112 + index*10, kind, len(data) if size_override is None else size_override, offset)
        blob.extend(data)
    return bytes(blob)
act33=struct.pack("<HIIIiiihBi",0x02e1,20,30,40,500,-6,1234,0,8,-12)
act34=struct.pack("<HIIIiiiBhBi",0x08c8,20,30,41,501,62,777,1,2,9,11)
skill=struct.pack("<HHIIIiiihhB",0x01de,91,123,456,789,100,200,-100,4,3,9)
ground=struct.pack("<HHIhhhI",0x0117,92,123,4,-5,6,89)
data=record(1,-1,act33)+record(2,101,act34)+record(3,222,skill)+record(4,333,ground)+record(5,444,b"x")+record(6,445,b"")
metadata=meta(10,b"ABC\x00")+meta(-1,b"\x01\x02")
cases = {
    "complete":build([(2,crypt_rrf(DATE,metadata),None),(1,data,None)]),
    "open-ended":build([(1,data,0)]),
    "partial-packet":build([(1,data+b"\x01\x02",len(data)+19)]),
    "partial-chunk":build([(7,crypt_rrf(DATE,metadata+b"\x01"),None)]),
    "negative-chunk":build([(7,crypt_rrf(DATE,metadata+struct.pack("<hi",1,-5)),None)]),
}
def normalize(x):
    if isinstance(x,bytes): return list(x)
    if isinstance(x,datetime.datetime): return {k:getattr(x,k) for k in ("year","month","day","hour","minute","second")}
    raise TypeError(type(x))
out=[]
with tempfile.TemporaryDirectory() as td:
    for key,blob in cases.items():
        path=pathlib.Path(td)/"synthetic.rrf";path.write_bytes(blob)
        snap=dataclasses.asdict(RRFReader().read(str(path)))
        snap.pop("path");snap.pop("mtime_ns")
        out.append({"name":key,"bytes":list(blob),"snapshot":snap})
def hx(data): return [f"{b:02X}" for b in data]
packets=[decode_act3(hx(act33)),decode_act3(hx(act34)),decode_skill2(hx(skill),{},{}),decode_groundskill(hx(ground))]
print(json.dumps({"cases":out,"decoded":packets},default=normalize,ensure_ascii=False,separators=(",", ":")))
