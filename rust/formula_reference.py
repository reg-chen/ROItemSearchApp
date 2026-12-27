"""Frozen skill-expression census. Only actual Python formula helpers supply
expected results; no Rust-generated value is an expected result."""
from pathlib import Path
import json
import re
import sys
import csv

HERE=Path(__file__).resolve().parent
OUT=HERE/"target"/"reference"
FIELDS=("Calculation","Special_Calculation","combo","combo_Special_Calculation",
        "Critical_hit","skill_SpecialATK","hits","combo_hits")

def main():
    frozen=Path(sys.argv[1]).resolve()
    sys.path.insert(0,str(frozen))
    import ro_core as core
    rows=list(csv.DictReader((frozen/"data"/"skillneme.csv").open(encoding="utf-8-sig")))
    profiles=[]
    for state in range(3):
        v={}
        for i,name in enumerate(core.STAGE17_STAT_NAMES):
            for prefix,value in (("total",103+i*3+state*5),("base",90+i),("job",10),("equip",13+i),("base_equip",5)):
                v[f"{prefix}_{name}"]=value
        v.update(BaseLv=([201,275,1][state]),BLV=([201,275,1][state]),JobLv=([1,60,1][state]),JLV=([1,60,1][state]),
                 Sklv=([1,10,3][state]),SLV=([1,10,3][state]),MHP=180001,MSP=7521,MHP_NOW=123456,MSP_NOW=4391,
                 WeaponWeight=2500,CartWeight=5500,ShieldWeight=1100,WeaponLevel=4+state%2,total_SRL=15,
                 total_PATK=51.5,total_SMATK=68.0,skill_focus_AGI=115,skill_focus_DEX=125)
        if state==2:
            # Signed arithmetic and substitution boundary, not legal character stats.
            v.update(total_STR=-7,total_INT=-3,total_DEX=0)
        profiles.append(v)
    def observe(name, formula, mode, state, weapon, size, learned,used):
        variables=profiles[state]
        prepared=core._stage17_replace_calls(formula,target_size=size,weapon_class=weapon,enabled_levels=learned,
                                             used_levels={i:1 for i in used})
        try:
            if mode=="hits":
                value=core._stage17_parse_hits(formula,variables["Sklv"],target_size=size,weapon_class=weapon,
                    enabled_levels=learned,used_levels={i:1 for i in used})
            elif mode=="main":
                _,value=core.stage17_eval_formula_with_vars(prepared,variables)
            else:
                value=core._stage17_safe_eval(prepared,variables)
        except (SyntaxError,NameError,ZeroDivisionError,TypeError,ValueError,OverflowError):
            value=None
        return dict(name=name,formula=formula,mode=mode,profile=state,weapon=weapon,size=size,learned=learned,used=used,expected=value)
    cases=[]
    for row in rows:
        for field in FIELDS:
            formula=(row[field] or "").strip()
            if not formula:continue
            mode="hits" if field in ("hits","combo_hits") else "direct" if field in ("Critical_hit","skill_SpecialATK") else "main"
            weapons=range(24) if "WPon(" in formula else [1]
            sizes=range(3) if "size(" in formula else [1]
            learned_ids=[int(x) for x in re.findall(r"GSklv\((\d+)\)",formula)]
            used_ids=[int(x) for x in re.findall(r"GUSklv\((\d+)\)",formula)]
            for state in range(3):
                for weapon in weapons:
                    for size in sizes:
                        cases.append(observe(f"{row['ID']}/{field}/{state}/{weapon}/{size}",formula,mode,state,weapon,size,
                                              {i:5 for i in learned_ids} if state else {}, used_ids if state else []))
    for formula in ["5/2","-5//2","-5%2","1.0//0.1","floor(5/2)","ceil(-5/2)","trunc(-5/2)",
                    "total_STR**2","(total_STR)**2","2**total_STR","2**-total_STR","2**(1+1)","2**65",
                    "floor(1e3)+0x10+0b100+0o11+1_000","(MHP_NOW/3+MSP_NOW/7)*Sklv","武器重量/10+盾牌重量/10+手推車重量/5",
                    "1/0","1<2","unknown_variable+1","__import__(1)","1.25e-3","2**-3","(-2)**3","True+1"]:
        for state in range(3):
            cases.append(observe(f"custom/{state}/{formula}",formula,"main",state,1,2,{},[]))
    OUT.mkdir(parents=True,exist_ok=True)
    (OUT/"skill-formulas.json").write_text(json.dumps(dict(profiles=profiles,cases=cases),ensure_ascii=False,allow_nan=False,separators=(",",":")),encoding="utf-8")
    print(f"Skill formula reference: {len(cases)} expressions, {sum(c['expected'] is None for c in cases)} rejected")

if __name__=="__main__":main()
