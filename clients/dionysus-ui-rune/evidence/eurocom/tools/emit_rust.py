"""Write the captured EuroCom Core previews as plain Rust data for the native catalogue.

Nodes and links are exactly Core's resource and relationship hits (IRI, label, role, direction);
property values are read from the accepted model by owner and predicate, and checked against the
value Core printed in its hit label, so the native drawing cannot disagree with Core silently.
"""
import json, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import run  # noqa: E402

NS = 'urn:daf:model:2b098f05-3cc7-4637-9a68-0dad07564747#'


def curie(i):
    return 'm:' + i[len(NS):] if i.startswith(NS) else '<' + i + '>'


def lit(v):
    return v.split('"^^')[0].strip('"')


def rs(s):
    return json.dumps(s, ensure_ascii=False)


def main(outdir, index, dest):
    idx = json.load(open(index))
    el, rels = idx['elements'], idx['relationships']
    report = json.load(open(os.path.join(outdir, 'report.json')))
    out = ['// @generated from Dafrion Core previews of the EuroCom reference twin; do not edit.',
           '// Regenerate with clients/dionysus-ui-rune/evidence/eurocom/tools/emit_rust.py.', '',
           'use super::{Capture, L, N};', '', 'pub const CAPTURES: &[Capture] = &[']
    mismatches = []
    for r in report:
        if r['status'] != 'CORE_PASS_NATIVE_UNVERIFIED':
            continue
        p = json.load(open(os.path.join(outdir, r['key'] + '.preview.json')))
        preds = [b['binding']['predicate'] for b in r['request']['definition'].get('bindings', []) if b['binding']['kind'] == 'property']
        preds += [h['source']['property'] for h in p['hits'] if h['source']['kind'] == 'property']
        if r['request']['definition'].get('preset') == 'daf:capability_heatmap':  # the preset's text columns, unknown cells in Core: no hit, so carried as asserted
            preds += [run.P + 'dCapability__Increments', run.P + 'dCapability__IncrementsToBe']
        preds = list(dict.fromkeys(preds))
        props = {}
        for h in p['hits']:
            if h['source']['kind'] == 'property':
                props.setdefault(h['source']['owner'], {})[h['source']['property']] = h['label']
        nodes, seen = [], set()
        for h in p['hits']:
            s = h['source']
            if s['kind'] != 'resource' or s['iri'] in seen:
                continue
            seen.add(s['iri'])
            e = el.get(curie(s['iri']), {'types': ['daf:?'], 'props': {}})
            vals = []
            for pr in preds:
                short = pr.rsplit('#', 1)[1]
                v = e['props'].get('dafp:' + short)
                if not v:
                    continue
                v = lit(v[0])
                shown = props.get(s['iri'], {}).get(pr)
                if shown is not None and ': ' in shown and lit(shown.rsplit(': ', 1)[1]) not in (v, v.rstrip('0').rstrip('.')):
                    mismatches.append((r['key'], s['iri'], short, v, shown))
                vals.append((short.split('__')[-1], v))
            nodes.append('N { iri: %s, label: %s, role: %s, class: %s, values: &[%s] }' % (
                rs(s['iri']), rs(h['label']), rs(h['role'] or ''), rs(e['types'][0].split(':')[1]),
                ', '.join('(%s, %s)' % (rs(a), rs(b)) for a, b in vals)))
        links = []
        for h in p['hits']:
            s = h['source']
            if s['kind'] != 'relationship':
                continue
            rk = next((t.split(':')[1] for t in rels.get(curie(s['iri']), {}).get('types', []) if t.startswith('dafrel:')), '')
            links.append('L { iri: %s, source: %s, target: %s, role: %s, kind: %s }' % (
                rs(s['iri']), rs(s['source']), rs(s['target']), rs(h['role'] or ''), rs(rk)))
        if r['key'] == 'gantt':  # lanes are shown by position, not as hits: carry the recorded relationships
            for k, rr in rels.items():
                if 'dafrel:dInitiativeIncreasesMaturityOf' in rr['types']:
                    a, b = (NS + x[2:] for x in (rr['props']['dafm:source'][0], rr['props']['dafm:target'][0]))
                    if a in seen and b in seen:
                        links.append('L { iri: %s, source: %s, target: %s, role: "lane", kind: "dInitiativeIncreasesMaturityOf" }' % (rs(NS + k[2:]), rs(a), rs(b)))
        out.append('    Capture {\n        key: %s,\n        core_type: %s,\n        revision: %s,\n        digest: %s,\n        nodes: &[\n%s\n        ],\n        links: &[\n%s\n        ],\n    },' % (
            rs(r['key']), rs(r['core_id']), rs(r['revision']), rs(r['digest']),
            '\n'.join('            %s,' % n for n in nodes), '\n'.join('            %s,' % l for l in links)))
    gaps = [(r['key'], r.get('status'), r.get('reason') or {'UNINTEGRATED': 'No Dafrion Core diagram type is mapped to this notation.', 'OUT_OF_SCOPE': 'Out of the requested scope.'}.get(r['status'], ''))
            for r in report if r['status'] != 'CORE_PASS_NATIVE_UNVERIFIED']
    out.append('];\n\n/// Notations with no EuroCom drawing, and why (from the acceptance run).')
    out.append('pub const GAPS: &[(&str, &str, &str)] = &[')
    out += ['    (%s, %s, %s),' % (rs(k), rs(s), rs(why)) for k, s, why in gaps]
    out.append('];')
    open(dest, 'w').write('\n'.join(out) + '\n')
    print('captures', sum(1 for r in report if r['status'] == 'CORE_PASS_NATIVE_UNVERIFIED'), 'mismatches', mismatches[:5], len(mismatches))


if __name__ == '__main__':
    main(*sys.argv[1:4])
