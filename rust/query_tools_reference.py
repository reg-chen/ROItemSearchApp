"""Differential checks over all frozen data. No Qt, no generated expected logic.
Run: cargo run --release --example query_tools -- ../data > /tmp/query-tools.json
     python query_tools_reference.py .. /tmp/query-tools.json
"""
import ast
import contextlib
import io
import json
import pathlib
import re
import random
import os
import sys
from collections import defaultdict
from typing import Any, Dict, Iterable, List, Mapping, Optional, Set, Tuple

root = pathlib.Path(sys.argv[1]).resolve()
data = root / "data"
rust = json.loads(pathlib.Path(sys.argv[2]).read_text())
def original(file, names, extra=None):
    tree=ast.parse((root/file).read_text(encoding="utf-8-sig"))
    nodes=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name in names]
    env={**globals(),**(extra or {})}
    exec(compile(ast.Module(body=nodes,type_ignores=[]),str(root/file),"exec"),env)
    return env
base=original("ro_core.py",{"enchant_route_label"},{"_stage13_re":re})
enchant=original("enchant.py",{"read_text_with_fallback","parse_enchant_list"},{"enchant_route_label":base["enchant_route_label"]})
lapine=original("lapine_upgrade.py",{"read_text_with_fallback","_skip_quoted_string","_skip_comment","_find_matching_brace","_decode_lua_string","_extract_scalar_int","_extract_scalar_bool","_extract_scalar_string","_extract_table_body","_iter_named_target_blocks","parse_lapine_upgrade_box","_parse_enumvar_string_table","parse_random_option_name_table","parse_enchant_name_table"})
reform=original("reform_viewer.py",{"read_text_with_fallback","parse_reform_info","parse_reform_item_list"})
with contextlib.redirect_stdout(io.StringIO()):
    e=enchant["parse_enchant_list"](data/"EnchantList.lua")
    l=lapine["parse_lapine_upgrade_box"](data/"lapineupgradebox.lub")
    f=reform["parse_reform_info"](data/"ItemReformSystem.lua")
    fg=reform["parse_reform_item_list"](data/"ItemReformSystem.lua")
    on=lapine["parse_random_option_name_table"](data/"AddRandomOptionNameTable.lua")
    en=lapine["parse_enchant_name_table"](data/"EnchantName.lua")
# Rune reader has no GUI or external dependencies.
sys.path.insert(0,str(root))
import rune_data
u=rune_data.rune_material_catalog(data,{})
def mats(m):return [{"code":k,"quantity":v} for k,v in m]
def cost(zeny, m):return {"zeny":zeny,"materials":mats(m)}
def chk(a,b,where):
    assert a==b, f"{where}: expected {str(a)[:400]}, got {str(b)[:400]}"
# Additional reviewed NPC records are separate from the frozen Python/client
# oracle; compare their exact ID/slot projection to the versioned catalog.
npc_data=json.loads((pathlib.Path(__file__).parent / "data/json/npc_enchants.json").read_text())
npc={t["id"]:t for t in npc_data["tables"]}
supplement=[t for t in rust["enchant"] if t["id"] in npc]
chk(set(npc),{t["id"] for t in supplement},"NPC table IDs")
for rt in supplement:
    expected=npc[rt["id"]]
    chk(expected["label"],rt["label"],"NPC label")
    chk(set(expected["hosts"]),{int(h.removeprefix("npc-id:")) for h in rt["targets"]},"NPC hosts")
    chk(set(expected["slots"]),set(rt["slots"]),"NPC slots")
    for socket,slot in rt["slots"].items():
        chk(set(expected["slots"][socket]),{int(r["output"].removeprefix("npc-id:")) for r in slot["rows"]},"NPC outcomes")
        assert all(r["kind"]=="listed" and r["rate"] is None for r in slot["rows"])
rust["enchant"]=[t for t in rust["enchant"] if t["id"] not in npc]
chk(len(e),len(rust["enchant"]),"enchant tables")
ecount=0
additional=0
source=(data/"EnchantList.lua").read_text()
for rt in rust["enchant"]:
    tid=rt["id"];pt=e[tid]
    chk(pt["route_label"],rt["label"],f"enchant {tid} label")
    chk(pt["slot_order"],rt["slot_order"],f"enchant {tid} order")
    chk(pt["target_items"],rt["targets"],f"enchant {tid} targets")
    reset=pt["reset"]
    chk(None if not reset else {"enabled":reset["enable"],"rate":reset["reset_rate"],"cost":cost(reset["zeny"],reset["materials"])},rt["reset"],f"enchant {tid} reset")
    chk(set(pt["slots"]),{int(x) for x in rt["slots"]},f"enchant {tid} slots")
    for sid,ps in pt["slots"].items():
        rs=rt["slots"][str(sid)]
        required=ps.get("require",{"zeny":0,"materials":[]})
        require=cost(required["zeny"],required["materials"])
        chk(require,rs["require"],f"enchant {tid}/{sid} require")
        rr={code:cost(r["zeny"],r["materials"]) for code,r in ps.get("random_require",{}).items()}
        chk(rr,rs["random_require"],f"enchant {tid}/{sid} random_require")
        rows=[]
        for grade,name,rate in ps.get("enchants",[]):
            rows.append(dict(kind="random",grade=grade,from_=None,output=name,rate=rate,cost=require))
        for kind in ("perfect","upgrade","perfect_upgrade","random_upgrade"):
            for r in ps.get(kind,[]):
                rows.append(dict(kind=kind,grade=None,from_=r.get("from"),output=r.get("name",r.get("to")),rate=r.get("rate"),cost=cost(r.get("zeny",0),r.get("materials",[]))))
        for r in rows:r["from"]=r.pop("from_")
        # The old regex required material braces, dropping valid Zeny-only recipes.
        # Accept the additional rows only if each exact call exists in the client source.
        remaining=list(rows)
        extras=[]
        for actual in rs["rows"]:
            if remaining and actual==remaining[0]:
                remaining.pop(0)
            else:
                fn={"perfect":"AddPerfectEnchant","upgrade":"AddUpgradeEnchant","perfect_upgrade":"AddPerfectUpgradeEnchant"}.get(actual["kind"])
                assert fn and actual["cost"]["materials"] == [], (tid,sid,actual,remaining[:1])
                args=[] if actual["from"] is None else [json.dumps(actual["from"])]
                args.extend([json.dumps(actual["output"]),str(actual["cost"]["zeny"])])
                assert f'Table[{tid}].Slot[{sid}]:{fn}({", ".join(args)})' in source
                extras.append(actual)
        assert not remaining,(tid,sid,remaining[:1])
        additional+=len(extras)
        ecount+=len(rows)
chk(len(l),len(rust["lapine"]),"lapine boxes")
for rb in rust["lapine"]:
    pb=l[rb["key"]]
    expected={k:pb[k] for k in ("key","item_id")}
    expected.update(min_refine=pb["need_refine_min"],max_refine=pb["need_refine_max"],option_min=pb["need_option_num_min"],not_socket_enchant=pb["not_socket_enchant_item"],source=pb["need_source_string"],targets=pb["target_items"])
    chk(expected,rb,f'lapine {rb["key"]}')
chk(on,rust["option_names"],"Lapine display templates")
chk(en,rust["effect_names"],"Lapine effect templates")
chk(len(f),len(rust["reform"]),"reforms")
quoted_reform_records=0
reform_source=(data/"ItemReformSystem.lua").read_text()
for rf in rust["reform"]:
    rid=rf["id"];pf=f[rid]
    expected=dict(id=rid,base=pf["BaseItem"],result=pf["ResultItem"],group=next((k for k,v in fg.items() if rid in v),None),materials=[{"code":m["name"],"quantity":m["count"]} for m in pf["Material"]],min_refine=pf["NeedRefineMin"],max_refine=pf["NeedRefineMax"],option_min=pf["NeedOptionNumMin"],empty_socket=pf["IsEmptySocket"],change_refine=pf["ChangeRefineValue"],preserve_socket=pf["PreserveSocketItem"],preserve_grade=pf["PreserveGrade"],information=pf["InformationString"])
    if expected["materials"] != rf["materials"]:
        # Original reform parser ignores bracketed string material keys.
        block=re.search(rf"\[{rid}\]\s*=\s*{{.*?Material\s*=\s*{{(.*?)}}",reform_source,re.S).group(1)
        materials=[dict(code=a or b,quantity=int(n)) for a,b,n in re.findall(r'(?:\["([^"]+)"\]|([A-Za-z0-9_]+))\s*=\s*(\d+)',block)]
        chk(materials,rf["materials"],f"reform {rid} source material keys")
        expected["materials"]=materials
        quoted_reform_records+=1
    chk(expected,rf,f"reform {rid}")
for p in u:
    for ms in [p["activation"],*[r["materials"] for r in p["runes"]],*[r["materials"] for r in p["upgrades"]]]:
        for m in ms:m.pop("name")
chk(u,rust["rune"],"rune complete catalogs")
print(f"Verified bracketed material keys in {quoted_reform_records} reform records omitted by Python.\nVerified {additional} additional original Zeny-only calls omitted by Python.\nVerified {len(e)} tables / {ecount} enchant rows, {len(l)} Lapine boxes / {len(on)} display templates / {len(en)} effect templates, {len(f)} reform records, {len(u)} stones (all material lists).")
