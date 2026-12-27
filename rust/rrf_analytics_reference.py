"""Generate synthetic analytics comparisons from frozen Qt-free replay modules."""
import pathlib
import sys
import json
import struct
from types import SimpleNamespace
sys.path.insert(0, str(pathlib.Path(sys.argv[1]).resolve()))
from rrf_damage_core import _decode_actor_entry11, decode_group_member, ReplaySourceIndex
from rrf_status import monster_hp_by_hit, target_status_intervals
def pack(op, fmt="", *args):
    return struct.pack("<H" + fmt, op, *args)
def actor(op,name, aid=400):
    fixed={0x09fd:90,0x09fe:83,0x09ff:84}[op]
    b=bytearray(fixed)+name+b"\x00"
    struct.pack_into("<HHBII",b,0,op,len(b),5,aid,12)
    struct.pack_into("<hhhh",b,13,150,1,1,0)
    struct.pack_into("<H",b,23,200)
    if op==0x09fd:
        struct.pack_into("<II",b,79,1000,900)
        b[67:73]=bytes([11,22,33,44,55,66])
    else:
        struct.pack_into("<II",b,72+(op==0x09ff),1000,900)
        b[63:66]=bytes([11,22,33])
    return bytes(b)
def unit(uid,owner):
    return pack(0x011f,"IIHHBB",uid,owner,10,11,126,1)
def cast(skill,owner):
    return pack(0x0117,"HIhhhI",skill,owner,1,10,11,0)
def hit(target,damage):
    return pack(0x01de,"HIIIiiihhB",5,123,target,1234,100,200,damage,1,1,3)
def set_status(key,aid,left,reduction):
    return pack(0x0983,"HIBIIiii",key,aid,1,left,left,reduction,0,0)
def status_icon(key,aid,on):
    return pack(0x0196,"HIB",key,aid,on)
def hx(b):
    return [f"{x:02X}" for x in b]
actor_cases=[actor(0x09fd,"角色".encode("cp950")),actor(0x09fe,"新怪".encode("big5")),actor(0x09ff,b"English")]
group=bytearray(72)+"隊伍".encode("big5")+b"\x00"
group[:2]=b"\xfb\x00"
struct.pack_into("<I",group,22,321)
group=bytes(group)
def chunk(kind,cid,data):
    return SimpleNamespace(container_type=kind,chunk_id=cid,data=data)
chunks=[chunk(3,1,b""),chunk(3,2,struct.pack("<I",123)),chunk(7,3,group),chunk(15,214,actor_cases[0]),chunk(17,5,unit(80,123))]
events=[(0,actor_cases[0]),(1,unit(10,321)),(2,unit(11,123)),(2,unit(11,321)),(3,cast(99,123)),(3,cast(99,321)),(4,pack(0x0120,"I",10)),(5,hit(400,200)),(6,pack(0x0977,"III",400,700,1000)),(8,set_status(22,400,50,0)),(9,set_status(1166,400,100,20)),(10,hit(400,0)),(10,hit(400,200)),(10,hit(400,300)),(11,status_icon(1166,400,0)),(12,pack(0x0a36,"IB",400,12)),(13,unit(12,321)),(15,pack(0x0091)),(16,hit(400,10)),(200,cast(99,123))]
packets=[SimpleNamespace(header=int.from_bytes(data[:2],"little"),data=data,time_ms=ms,index=i) for i,(ms,data) in enumerate(events)]
snapshot=SimpleNamespace(chunks=chunks,packets=packets,chunks_for=lambda kind:[c for c in chunks if c.container_type==kind])
source=ReplaySourceIndex(snapshot)
queries=[(80,0,1,None,None,"after"),(400,0,1,None,None,"after"),(10,0,2,None,None,"after"),(10,0,8,None,None,"after"),(11,0,2,None,None,"after"),(12,0,1,None,None,"after"),(91,99,4,None,10,"after"),(91,99,3,4,10,"after"),(91,99,3,4,10,"before"),(91,99,190,None,20,"before"),(91,98,99,None,10,"both"),(123,0,99,None,None,"after")]
markers={};hit_states={}
spans=target_status_intervals(packets,{},markers=markers,hit_states=hit_states)
def packet_dict(p):
    return dict(header=p.header,data=list(p.data),time_ms=p.time_ms,index=p.index)
print(json.dumps(dict(
    actors=[dict(bytes=list(b),expected=_decode_actor_entry11(hx(b),len(b),kind)) for b,kind in zip(actor_cases,("move","new","stand"))],
    group=dict(bytes=list(group),expected=decode_group_member(hx(group))),
    packets=[packet_dict(p) for p in packets],
    chunks=[dict(container_type=c.container_type,chunk_id=c.chunk_id,data=list(c.data)) for c in chunks],
    queries=[dict(args=q,expected=source.resolve(q[0],q[1],q[2],index=q[3],window_ms=q[4],direction=q[5])) for q in queries],
    hp=monster_hp_by_hit(packets),spans=spans,markers=markers,hit_states=hit_states,
),ensure_ascii=False,separators=(",",":")))

