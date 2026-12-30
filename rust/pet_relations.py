"""Build display-only pet relation metadata from a locally supplied Ntome pet page.
No network access; item effects come from official iteminfo at runtime. Ambiguous
names are retained as unresolved rather than assigned arbitrary IDs.
"""
from html.parser import HTMLParser
import argparse
from pathlib import Path
from datetime import date
import re, json, collections, unicodedata
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('input', type=Path)
parser.add_argument('--data', type=Path, default=Path(__file__).resolve().parents[1] / 'data')
parser.add_argument('--output', type=Path, required=True)
parser.add_argument('--date', required=True, type=date.fromisoformat)
args = parser.parse_args()

class TableParser(HTMLParser):

    def __init__(self):
        super().__init__()
        self.table = -1
        self.rows = []
        self.cells = None
        self.cur = None

    def handle_starttag(self, t, a):
        if t == 'table':
            self.table += 1
        if t == 'tr':
            self.cells = []
        if t in ('td', 'th') and self.cells is not None:
            self.cur = ''
        if t == 'br' and self.cur is not None:
            self.cur += '\n'

    def handle_data(self, d):
        if self.cur is not None:
            self.cur += d

    def handle_endtag(self, t):
        if t in ('td', 'th') and self.cur is not None:
            self.cells.append(self.cur.strip())
            self.cur = None
        if t == 'tr' and self.cells is not None:
            self.rows.append((self.table, self.cells))
            self.cells = None

def norm(s):
    return unicodedata.normalize('NFKC', s.strip())
records = {}
for path in (args.data / 'iteminfo_new.lua', args.data / 'USER_iteminfo_new.lua'):
    parts = re.split('\\[(\\d+)\\]\\s*=\\s*\\{', Path(path).read_text(encoding='utf-8-sig'))
    for i in range(1, len(parts), 2):
        n = re.search('\\bidentifiedDisplayName\\s*=\\s*"([^"]+)"', parts[i + 1])
        if n:
            records[int(parts[i])] = (n[1], parts[i + 1])
names = collections.defaultdict(set)
eggs = collections.defaultdict(set)
for id, (name, body) in records.items():
    names[norm(name)].add(id)
    if 9000 <= id <= 10000 and ('寵物蛋' in name or '寵物蛋' in body):
        eggs[norm(name.removesuffix('寵物蛋'))].add(id)
aliases = {'蝗蟲': '搖滾蝗蟲', '狸貓': '貍貓'}

def pet_id(name):
    verified = {'思凱樂頓骷髏貓': (9101, '思凱樂頓骷髏貓寵物箱'), '邪骸獅獸': (9113, '邪骸獅獸寵物箱'), '水手小鴨': (9125, '水手小鴨玩偶寵物蛋'), '七彩地龍II': (9098, '七彩地龍寵物蛋II'), '赤焰小惡魔II': (9097, '赤焰小惡魔寵物蛋II')}
    if name in verified:
        id, expected = verified[name]
        if records.get(id, ('', ''))[0] == expected:
            return id
    ids = eggs[norm(aliases.get(name, name))]
    return next(iter(ids)) if len(ids) == 1 else None

def item(name, quantity=1):
    name = name.strip()
    verified = {'古魔法書本': (1006, '古魔法書', '老舊'), '死亡之扣環': (10031, '死亡之扣環', '無顱武士'), '靈氣之花(黃)': (6110, '靈氣之花', '惡魔侍者'), '靈氣之花(藍)': (6113, '靈氣之花', '惡魔女僕'), '火焰之冰': (12374, '火焰冰', '炙燄魔'), '甜美的柺杖糖': (12225, '甜美的 柺杖糖', '聖誕哥布靈'), '傑勒比结晶': (909, '傑勒比結晶', ''), '枴杖糖': (530, '柺杖糖', '')}
    if name in verified:
        id, expected, evidence = verified[name]
        record = records.get(id, ('', ''))
        if record[0] == expected and evidence in record[1]:
            return {'item_id': id, 'quantity': quantity}
    ids = names[norm(name)]
    if len(ids) == 1:
        return {'item_id': next(iter(ids)), 'quantity': quantity}
    return {'unresolved_name': name, 'quantity': quantity, 'candidates': sorted(ids)}

def split_materials(text):
    return [item(n, int(q.replace(',', ''))) for n, q in re.findall('([^、\\n／：:]+?)\\s*[×xX]\\s*([\\d,]+)', text)]
parser = TableParser()
parser.feed(args.input.read_text(encoding='utf-8'))
out = {}
unmatched = []
for category, cols in enumerate((6, 5, 4)):
    rows = [r for i, r in parser.rows if i == category and len(r) == cols][1:]
    for r in rows:
        petnames = [n for n in r[0].split('\n') if n and '絕版' not in n and ('未實裝' not in n)]
        for name in petnames:
            eid = pet_id(name)
            if eid is None:
                unmatched.append((category, name))
                continue
            relation = {'category': ['normal', 'evolved', 'mvp'][category]}
            if category == 0:
                tame = r[1].split('\n')[0].strip()
                food = r[4].split('\n')[0].strip()
                accessory = r[5].split('\n')[0].strip()
                for field, value in [('tame', tame), ('food', food), ('accessory', accessory)]:
                    if value not in ('', '-', '—'):
                        relation[field] = item(value)
                if '自動餵食' in r[4]:
                    relation['auto_feed'] = True
                extras = split_materials('\n'.join(r[1].split('\n')[1:]))
                if extras:
                    relation['exchange_materials'] = extras
            else:
                parent = r[1].split('\n')[0].strip()
                if parent not in ('', '-', '—'):
                    pid = pet_id(parent)
                    relation['evolve_from'] = {'item_id': pid, 'quantity': 1} if pid else {'unresolved_name': parent, 'quantity': 1, 'candidates': []}
                    materials = split_materials('\n'.join(r[1].split('\n')[1:]))
                    if materials:
                        relation['evolution_materials'] = materials
                if category == 1 and r[4].strip() not in ('', '-', '—'):
                    relation['accessory'] = item(r[4].strip())
            if eid in out:
                raise ValueError(('duplicate pet', eid, name))
            out[eid] = relation
print('matched', len(out), 'unmatched', len(unmatched), unmatched)

def allrefs(r):
    for k in ['tame', 'food', 'accessory', 'evolve_from']:
        if k in r:
            yield r[k]
    for k in ['exchange_materials', 'evolution_materials']:
        yield from r.get(k, [])
refs = [x for r in out.values() for x in allrefs(r)]
print('refs', len(refs), 'resolved', sum(('item_id' in x for x in refs)), 'unresolved', [(x.get('unresolved_name'), x.get('candidates')) for x in refs if 'item_id' not in x][:50])
obj = {'schema_version': 1, 'source': 'https://ro.ntome.com/pet', 'source_date': args.date.isoformat(), 'pets': dict(sorted(out.items()))}
args.output.write_text(json.dumps(obj, ensure_ascii=False, indent=2) + '\n')
