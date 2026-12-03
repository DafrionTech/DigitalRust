"""Write the converted legacy EuroCom views (Core scenes) as Rust data for the native catalogue.

Nodes and links are exactly the saved diagram's resource and relationship hits; the DAF class
comes from the accepted model. Usage: emit_legacy.py <out dir with report.json> <index.json> <dest.rs>
"""
import json, os, sys

NS = 'urn:daf:model:2b098f05-3cc7-4637-9a68-0dad07564747#'
rs = lambda s: json.dumps(s, ensure_ascii=False)


def main(outdir, index, dest):
    idx = json.load(open(index))
    el, rels = idx['elements'], idx['relationships']
    report = [r for r in json.load(open(os.path.join(outdir, 'report.json'))) if r['status'] == 'RENDERED']
    out = ['// @generated from Dafrion Core renders of the Dafrion-valid legacy (Sparx EA) EuroCom views; do not edit.',
           '// Regenerate with clients/dionysus-ui-rune/evidence/eurocom/tools/emit_legacy.py.', '',
           'use super::{Capture, L, N};', '', '/// (view name, legacy file, capture)', 'pub const LEGACY: &[(&str, &str, Capture)] = &[']
    for r in report:
        s = json.load(open(os.path.join(outdir, r['file'][:-len('.view.json')] + '.scene.json')))
        seen, nodes, links = set(), [], []
        for h in s['hits']:
            src = h['source']
            if src['kind'] == 'resource' and src['iri'] not in seen:
                seen.add(src['iri'])
                cls = el.get('m:' + src['iri'][len(NS):], {'types': ['daf:?']})['types'][0].split(':')[1]
                nodes.append('N { iri: %s, label: %s, role: "component", class: %s, values: &[] }' % (rs(src['iri']), rs(h['label']), rs(cls)))
            elif src['kind'] == 'relationship':
                kind = next((t.split(':')[1] for t in rels.get('m:' + src['iri'][len(NS):], {}).get('types', []) if t.startswith('dafrel:')), '')
                links.append('L { iri: %s, source: %s, target: %s, role: "connection", kind: %s }' % (rs(src['iri']), rs(src['source']), rs(src['target']), rs(kind)))
        out.append('    (\n        %s,\n        %s,\n        Capture {\n            key: "architecture",\n            core_type: "architecture",\n            revision: %s,\n            digest: %s,\n            nodes: &[\n%s\n            ],\n            links: &[\n%s\n            ],\n        },\n    ),' % (
            rs(r['name']), rs(r['file']), rs(r['revision']), rs(r['digest']), '\n'.join('                %s,' % n for n in nodes), '\n'.join('                %s,' % l for l in links)))
    out.append('];')
    open(dest, 'w').write('\n'.join(out) + '\n')
    print(len(report), 'legacy views')


if __name__ == '__main__':
    main(*sys.argv[1:4])
