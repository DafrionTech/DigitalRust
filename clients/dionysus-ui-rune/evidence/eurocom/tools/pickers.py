"""Pick a bounded, connected selection of real EuroCom elements for each mapping row."""
import json, sys
from collections import defaultdict, deque

NS = 'urn:daf:model:2b098f05-3cc7-4637-9a68-0dad07564747#'
SEEDS = ['m:element_4fbf844c_01f3_423f_9d8c_24246e008d6e',  # dCapability "Go to Market"
         'm:element_d0962d4a_792e_445b_9139_2078a6441c40']  # descriptor's process seed


def load(index):
    d = json.load(open(index))
    return d['elements'], d['relationships']


def iri(curie):
    return curie.strip('<>') if curie.startswith('<') else NS + curie[2:]


def name(el, k):
    p = el[k]['props']
    return (p.get('dafp:name') or p.get('rdfs:label') or [''])[0]


def pick(el, rels, roots, limit=12, rel_types=None, fill=True):
    """BFS over recorded relationships whose both ends have a root type; seeds first."""
    want = {'daf:' + r for r in roots}
    pool = {k for k, v in el.items() if want & set(v['types']) and not any(t.startswith('dafi:External') for t in v['types'])}
    adj = defaultdict(set)
    for r in rels.values():
        s, t = r['props'].get('dafm:source', [None])[0], r['props'].get('dafm:target', [None])[0]
        if rel_types and not set(r['types']) & set(rel_types):
            continue
        if s in pool and t in pool and s != t:
            adj[s].add(t); adj[t].add(s)
    if not pool:
        return []
    starts = [s for s in SEEDS if s in pool and adj[s]] or sorted(pool, key=lambda k: (-len(adj[k]), k))
    out, seen, q = [], set(), deque([starts[0]])
    while q and len(out) < limit:
        k = q.popleft()
        if k in seen: continue
        seen.add(k); out.append(k)
        q.extend(sorted(adj[k] - seen))
    # Unrelated roots (e.g. capabilities): fill with further real members up to a meaningful count.
    for k in sorted(pool - seen, key=lambda k: (k not in SEEDS, k)):
        if not fill or len(out) >= min(limit, 8): break
        out.append(k); seen.add(k)
    # Cover every root type when the walk did not reach one.
    for r in want:
        if not any(r in el[k]['types'] for k in out):
            extra = sorted(k for k in pool if r in el[k]['types'])[:max(1, limit // 4)]
            out.extend(extra)
    return out[:max(limit, len(out))]


if __name__ == '__main__':
    el, rels = load(sys.argv[1])
    for k in pick(el, rels, sys.argv[2].split(',')):
        print(k, el[k]['types'][0], name(el, k))
