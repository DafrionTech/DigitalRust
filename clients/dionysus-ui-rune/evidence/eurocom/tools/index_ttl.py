"""Index a DAF Turtle export (read-only) into elements and relationships for selection discovery.

shortcut: regex-level Turtle reader for the exporter's regular layout, not a full parser; Core
readiness remains the authority on what a selection supports.
"""
import json, re, sys
from collections import defaultdict

STR = r'"""(?:.|\n)*?"""|"(?:[^"\\]|\\.)*"'
TOKEN = re.compile(rf'({STR})(\^\^\S+|@[a-z-]+)?|<[^>]*>|[^\s;,.]+(?:\.[^\s;,.]+)*|[;,.]')

def statements(text):
    toks = [m.group(0) for m in TOKEN.finditer(text)]
    subj = pred = None
    i = 0
    triples = []
    while i < len(toks):
        t = toks[i]
        if t.startswith('@prefix'):
            i += 4; continue
        if subj is None:
            subj = t; pred = None; i += 1; continue
        if pred is None:
            pred = t; i += 1; continue
        triples.append((subj, pred, t)); i += 1
        sep = toks[i] if i < len(toks) else '.'
        i += 1
        if sep == ';': pred = None
        elif sep == '.': subj = pred = None
    return triples

def main(paths, out):
    el = defaultdict(lambda: {"types": [], "props": {}})
    rels = defaultdict(lambda: {"types": [], "props": {}})
    for p in paths:
        for s, pr, o in statements(open(p, encoding='utf-8').read()):
            if not (s.startswith('m:') or s.startswith('<urn:dafrion:quantity:')): continue
            d = rels if s.startswith('m:relationship_') else el
            if pr == 'a':
                d[s]["types"].append(o)
            else:
                d[s]["props"].setdefault(pr, []).append(o.strip('"') if o.startswith('"') else o)
    elements = {k: v for k, v in el.items() if any(t.startswith('daf:d') for t in v["types"])}
    json.dump({"elements": elements, "relationships": rels}, open(out, 'w'), indent=0)
    print(len(elements), 'elements', len(rels), 'relationships')

if __name__ == '__main__':
    main(sys.argv[1:-1], sys.argv[-1])
