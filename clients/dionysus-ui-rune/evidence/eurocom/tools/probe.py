"""Ask Core for readiness of each mapped A/B notation on its default EuroCom selection."""
import csv, json, sys, urllib.request
sys.path.insert(0, sys.argv[0].rsplit('/', 1)[0])
from pickers import load, pick, iri, name  # noqa: E402

CORE = 'http://127.0.0.1:8099/v1'


def post(path, body):
    req = urllib.request.Request(CORE + path, json.dumps(body).encode(), {'content-type': 'application/json'})
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read() or b'{}')


if __name__ == '__main__':
    mapping, index, out = sys.argv[1:4]
    el, rels = load(index)
    rows = list(csv.DictReader(open(mapping), delimiter='\t'))
    res = []
    for row in rows:
        if not row['key']: continue
        sel = pick(el, rels, row['roots'].split(',')) if row['roots'] != '-' else []
        r = {'key': row['key'], 'core_id': row['core_id'], 'class': row['class'], 'roots': row['roots'],
             'selection': [{'iri': iri(k), 'type': el[k]['types'][0], 'name': name(el, k)} for k in sel]}
        if row['core_id'] != '-' and sel:
            st, body = post('/diagrams/candidates', {'schema_version': '1.0', 'request_id': 'probe-' + row['key'],
                                                    'title': row['key'], 'resources': [x['iri'] for x in r['selection']]})
            c = next((c for c in body.get('candidates', []) if c['type_id'] == row['core_id']), None)
            r.update(revision=body.get('source_revision'), candidate=c, http=st)
        res.append(r)
        c = r.get('candidate') or {}
        print(f"{row['key']:18} {row['core_id']:22} n={len(sel):2} {json.dumps(c.get('readiness'))} {c.get('unsuited_reason') or ''}")
    json.dump(res, open(out, 'w'), indent=1)
