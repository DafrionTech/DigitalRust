"""Convert Dafrion-valid legacy (Sparx EA imported) EuroCom views to new-engine diagrams and render them.

Follows `digitalrust_view::NativeDiagram::migrate_legacy`: membership is the saved occurrences'
elements and the connectors' relationships, nothing else; each occurrence's EA origin becomes a
view-only pin. Type: `architecture` (box and line, layout editable). Saves only into the Core
instance's scratch state root; the model is never written.
"""
import json, os, sys, urllib.parse, urllib.request

CORE = 'http://127.0.0.1:8099/v1'


def call(method, path, body=None):
    req = urllib.request.Request(CORE + path, None if body is None else json.dumps(body).encode(), {'content-type': 'application/json'}, method=method)
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            return e.code, json.loads(raw)
        except ValueError:
            return e.code, {'message': raw.decode('utf-8', 'replace')}


def scene(iri):
    return call('GET', '/diagrams/scene?' + urllib.parse.urlencode({'iri': iri}))


def convert(path, out):
    v = json.load(open(path))
    key = os.path.basename(path)[:-len('.view.json')]
    res = list(dict.fromkeys(n['element_id'] for n in v['nodes']))
    rel = list(dict.fromkeys(c['relationship_id'] for c in v['connectors']))
    r = {'file': os.path.basename(path), 'name': v['name'], 'legacy_nodes': len(v['nodes']), 'legacy_connectors': len(v['connectors']),
         'resources': len(res), 'relationships': len(rel), 'diagram_type': 'architecture'}
    st, c = call('POST', '/diagrams', {'schema_version': '1.0', 'request_id': 'legacy-' + key.rsplit('__', 1)[-1], 'twin_id': 'eurocom-reference',
                                       'title': v['name'], 'requested_type': 'architecture', 'resources': res, 'relationships': rel})
    if st != 200:
        r.update(status='CONVERT_FAILED', reason=c.get('message'))
        return r
    iri = c['view_iri']
    st, s = scene(iri)
    if st != 200:
        r.update(status='RENDER_FAILED', reason=s.get('message'))
        return r
    # One pin per drawn element occurrence, at its first EA occurrence's origin (EA may draw an element twice).
    origin = {}
    for n in v['nodes']:
        origin.setdefault(n['element_id'], (n['bounds']['x'], n['bounds']['y']))
    occ = {h['source']['iri']: h['occurrence_id'] for h in s['hits'] if h['source']['kind'] == 'resource' and h.get('path') == []}
    pins = [{'occurrence_id': occ[e], 'x': float(x), 'y': float(y)} for e, (x, y) in origin.items() if e in occ]
    r['layout_editable'] = s.get('layout_editable', False)
    if pins and s.get('layout_editable'):
        st, u = call('PUT', '/diagrams/state', {'schema_version': '1.0', 'iri': iri, 'expected_version': s['version'],
                                                'state': {'pins': pins, 'hidden': [], 'collapsed': []}})
        if st != 200:
            r.update(pin_error=u.get('message'))
        else:
            st, s = scene(iri)
    drawn = {h['source']['iri'] for h in s['hits'] if h['source']['kind'] == 'resource'}
    drawn_rel = {h['source']['iri'] for h in s['hits'] if h['source']['kind'] == 'relationship'}
    r.update(status='RENDERED', view_iri=iri, pins=len(pins), duplicate_occurrences=len(v['nodes']) - len(origin),
             missing_elements=[e for e in res if e not in drawn], missing_relationships=[x for x in rel if x not in drawn_rel],
             extra_relationships=len(drawn_rel - set(rel)), size=[s['width'], s['height']], digest=s['canonical_digest'],
             revision=s['source_revision'], renderer=s['renderer_version'], diagnostics=s['diagnostics'])
    open(os.path.join(out, key + '.svg'), 'w').write(s['svg'])
    json.dump(s, open(os.path.join(out, key + '.scene.json'), 'w'), indent=1)
    return r


if __name__ == '__main__':
    views, validate, out = sys.argv[1:4]
    os.makedirs(out, exist_ok=True)
    ok = sorted(f[:-3] for f in os.listdir(validate) if f.endswith('.rc') and open(os.path.join(validate, f)).read().strip() == '0')
    report = [convert(os.path.join(views, k + '.view.json'), out) for k in ok]
    json.dump(report, open(os.path.join(out, 'report.json'), 'w'), indent=1)
    for r in report:
        print(f"{r['name'][:36]:36} {r['status']:9} pins={r.get('pins')} editable={r.get('layout_editable')} miss={len(r.get('missing_elements', []))}/{len(r.get('missing_relationships', []))} extra_rel={r.get('extra_relationships')} {r.get('reason') or r.get('pin_error') or ''} {'; '.join(r.get('diagnostics', []))[:80]}")
