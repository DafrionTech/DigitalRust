"""Validate every scoped DigitalRust notation against the live EuroCom twin through Core previews.

Read-only: only /diagrams/candidates and /diagrams/preview are called; nothing is saved.
Every binding names an asserted DAF property or first-class relationship; none invents data.
"""
import csv, hashlib, json, os, sys, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pickers import load, pick, iri, name  # noqa: E402

CORE = 'http://127.0.0.1:8099/v1'
D, P, R = 'https://freetakteam.github.io/DAF/model#', 'https://freetakteam.github.io/DAF/property#', 'https://freetakteam.github.io/DAF/relationship#'


def res(role, cls):
    return {'role': role, 'class_iris': [D + c for c in cls], 'binding': {'kind': 'resource'}}


def prop(role, cls, p):
    return {'role': role, 'class_iris': [D + c for c in cls], 'binding': {'kind': 'property', 'predicate': p if '://' in p else P + p}}


def rel(role, cls, r, direction='outgoing'):
    return {'role': role, 'class_iris': [D + c for c in cls], 'binding': {'kind': 'relationship', 'relationship_type': R + r, 'direction': direction}}


# key -> how to select and bind. 'gap' = no asserted EuroCom data for the notation's required semantics.
SPEC = {
    'current-state': dict(bindings=[res('system', ['dApplicationComponent']), prop('group', ['dApplicationComponent'], 'dApplicationComponent__ApplicationType')],
                          rels=['dafrel:dApplicationConnectedWithApplication']),
    'architecture': dict(rels=['dafrel:dApplicationConnectedWithApplication', 'dafrel:dApplicationComponentRealizesLogicalComponent', 'dafrel:dApplicationExposesService']),
    'high-level': dict(),
    'deployment': dict(roots=['dDeploymentNode', 'dApplicationComponent', 'dLocation'], rels=['dafrel:dApplicationRunsInNode', 'dafrel:dLocationHostsNode'],
                       bindings=[res('artifact', ['dApplicationComponent']), res('host', ['dDeploymentNode']), res('zone', ['dLocation'])],
                       note='Roots dCluster/dContainer have no EuroCom instances; application-runs-in-node and location-hosts-node are the recorded hosting facts.'),
    'nested': dict(roots=['dNetwork', 'dDeploymentNode'], rels=['dafrel:dNetworkContainsNode'],
                   bindings=[res('container', ['dNetwork']), res('member', ['dDeploymentNode']), rel('containment', ['dDeploymentNode'], 'dNetworkContainsNode', 'incoming')],
                   note='No recorded containment among dOrganizationUnit/dCapability; dNetworkContainsNode is the only typed containment relationship in EuroCom.'),
    'layers': dict(gap='No asserted layer classification on dApplicationComponent or dLogicalAppComponent.'),
    'delta': dict(gap='No explicit baseline revision or change assertions; a same-revision before_revision would be a fabricated delta.'),
    'medallion': dict(gap='No asserted bronze/silver/gold (or other) data tier on dTable or dDataEntity.'),
    'flowchart': dict(roots=['dBusinessProcess'], rels=['dafrel:dProcessFlowsToProcess']),
    'swimlane': dict(gap='No typed role-to-process allocation; dRole relates only to dCapability, dOrganizationUnit and unresolved generic connectors.'),
    'process': dict(roots=['dBusinessProcess', 'dBusinessService'], rels=['dafrel:dProcessFlowsToProcess', 'dafrel:dProcessOrchestratesService']),
    'data-flow': dict(rels=['dafrel:dBizServUsesDataEntity']),
    'sequence': dict(gap='No asserted interaction order and no typed message relationships between dController and dAPIOperation.'),
    'integration': dict(gap='dp_integration needs distinct source/platform/consumer classes; EuroCom application-to-application links cannot be split into source and consumer by class without inventing roles. Notation equivalence of dp_integration to DigitalRust integration is also unverified.'),
    'schema': dict(roots=['dTable']),
    'dependency': dict(rels=['dafrel:dLogicalApplicationComponentSupportsCapability', 'dafrel:dApplicationComponentRealizesLogicalComponent'], roots=['dCapability', 'dLogicalAppComponent', 'dApplicationComponent']),
    'uml': dict(rels=['dafrel:dModelClassAssociatesModelClass']),
    'er': dict(roots=['dDataEntity'], rels=['dafrel:dEntityAssociatesEntity']),
    'tree': dict(roots=['dGoal'], rels=['dafrel:dGoalAggregatesGoal'], bindings=[res('node', ['dGoal']), rel('parent_link', ['dGoal'], 'dGoalAggregatesGoal')]),
    'org-chart': dict(rels=['dafrel:dRoleisAssociatedToOrganization'],
                      bindings=[res('member', ['dRole']), res('team', ['dOrganizationUnit']), rel('reporting', ['dRole'], 'dRoleisAssociatedToOrganization')]),
    'pyramid': dict(roots=['dGoal'], rels=['dafrel:dGoalAggregatesGoal'], bindings=[res('level', ['dGoal']), prop('order', ['dGoal'], 'dGoal__Priority')]),
    'venn': dict(rel_pairs=('dafrel:dResourceSupportsCapability', 3),
                 bindings=[res('set', ['dCapability']), res('member', ['dResource'])]),
    'treemap': dict(quantity_unit='FTE', bindings=[res('node', ['dQuantityValue']), prop('weight', ['dQuantityValue'], 'dQuantityValue__amount')],
                    note='Roots carry sizes only through dQuantityValue indirection (HeadCount/FTEs); the FTE quantity values are selected directly.'),
    'fishbone': dict(gap='No dRisk instances and no asserted causal relationships for dIssue.'),
    'loop': dict(roots=['dMeasurementIndicator']),
    'timeline': dict(roots=['dInitiative'], bindings=[res('event', ['dInitiative']), prop('date', ['dInitiative'], 'dInitiative__startDate')]),
    'gantt': dict(roots=['dInitiative'], preset='daf:gantt'),
    'kanban': dict(roots=['dInitiative'], bindings=[res('item', ['dInitiative']), prop('state', ['dInitiative'], 'status')]),
    'story-map': dict(roots=['dBusinessService', 'dBusinessUseCase', 'dUserStory'], rels=['dafrel:dBizServIsDescribedByUseCase', 'dafrel:dUseCaseHasStory'],
                      bindings=[res('activity', ['dBusinessService']), res('task', ['dBusinessUseCase']), res('story', ['dUserStory'])]),
    'user-journey': dict(gap='No explicit journey stage ordering on dActor/dBusinessUseCase.'),
    'bar': dict(quantity_unit='FTE', bindings=[res('category', ['dQuantityValue']), prop('value', ['dQuantityValue'], 'dQuantityValue__amount')],
                note='dMeasurementIndicator levels are dQuantityValue resources; FTE quantities share one unit.'),
    'line': dict(gap='No ordered observation series for any dMeasurementIndicator; dFinancialPeriod has no instances.'),
    'scatter': dict(roots=['dCapability'], bindings=[res('item', ['dCapability']), prop('x', ['dCapability'], 'dCapability__Criticality'), prop('y', ['dCapability'], 'dCapability__Risk')]),
    'radar': dict(roots=['dCapability'], gap='Core requires at least three comparable numeric value bindings per series; dCapability asserts only two numeric properties (Criticality, Risk) and dMeasurementIndicator levels are single dQuantityValue amounts.'),
    'polar': dict(gap='No angular or cyclical values asserted.'),
    'waterfall': dict(gap='No dFinancialPeriod, dCostPeriod or dRevenuePeriod instances; no signed components.'),
    'heatmap': dict(roots=['dCapability'], preset='daf:capability_heatmap'),
    'sankey': dict(gap='No quantified directed flows between dResource and dBusinessProcess.'),
    'quadrant': dict(roots=['dCapability'], bindings=[res('item', ['dCapability']), prop('x', ['dCapability'], 'dCapability__Criticality'), prop('y', ['dCapability'], 'dCapability__Risk')]),
    'wardley': dict(gap='No asserted visibility or evolution stage on dCapability/dBusinessService.'),
    'exploded': dict(gap='No asserted part order or offset; dContainer has no instances.'),
    'plan': dict(gap='No asserted placement (x, y, width, depth) for dLocation or dDeploymentNode.'),
}

UNMAPPED = {
    'service-blueprint': 'UNINTEGRATED', 'event-model': 'UNINTEGRATED', 'schedule-network': 'UNINTEGRATED',
    'trace': 'UNINTEGRATED', 'matrix': 'UNINTEGRATED', 'steps': 'UNINTEGRATED', 'unit-grid': 'UNINTEGRATED',
    'git-graph': 'OUT_OF_SCOPE', 'sbgn': 'OUT_OF_SCOPE',
}


def post(path, body):
    req = urllib.request.Request(CORE + path, json.dumps(body).encode(), {'content-type': 'application/json'})
    try:
        with urllib.request.urlopen(req, timeout=300) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            return e.code, json.loads(raw)
        except ValueError:
            return e.code, {'error': raw.decode('utf-8', 'replace')}


def select(el, rels, key, roots, spec):
    if 'rel_pairs' in spec:  # endpoints of the first N recorded relationships of one type
        rs_ = sorted((r['props']['dafm:target'][0], r['props']['dafm:source'][0]) for r in rels.values() if spec['rel_pairs'][0] in r['types'])
        return [k for pair in rs_[:spec['rel_pairs'][1]] for k in pair]
    if 'quantity_unit' in spec:
        q = sorted(k for k, v in el.items() if 'daf:dQuantityValue' in v['types']
                   and v['props'].get('dafp:dQuantityValue__unit', [''])[0] == spec['quantity_unit'])
        return q[:12]
    return pick(el, rels, spec.get('roots', roots), rel_types=spec.get('rels'), fill=not spec.get('rels'))


def svg_checks(svg, hits):
    ids = [h['occurrence_id'] for h in hits]
    bad = [h['occurrence_id'] for h in hits if not all(map(lambda v: v == v and abs(v) < 1e7, h['bounds'].values()))
           or h['bounds']['width'] < 0 or h['bounds']['height'] < 0]
    return {'svg_nonempty': svg.startswith('<svg') and len(svg) > 200, 'unique_occurrences': len(ids) == len(set(ids)), 'bad_bounds': bad}


def main(mapping, index, outdir):
    el, rels = load(index)
    rows = [r for r in csv.DictReader(open(mapping), delimiter='\t') if r['key']]
    report = []
    for row in rows:
        key, cid, cls = row['key'], row['core_id'], row['class']
        r = {'key': key, 'core_id': cid, 'class': cls, 'roots': row['roots'], 'requirement': row['data_requirement']}
        report.append(r)
        if key in UNMAPPED:
            r['status'] = UNMAPPED[key]
            r['finding'] = 'missing_mapping' if r['status'] == 'UNINTEGRATED' else 'out_of_scope'
            continue
        if not ('A' in cls or 'B' in cls):
            r['status'], r['finding'] = 'OUT_OF_SCOPE', 'class_not_requested'
            continue
        spec = SPEC.get(key, {})
        sel = select(el, rels, key, row['roots'].split(','), spec)
        r['selection'] = [{'iri': iri(k), 'type': el[k]['types'][0][4:], 'name': name(el, k)} for k in sel]
        r['note'] = spec.get('note')
        iris = [x['iri'] for x in r['selection']]
        st, cand = post('/diagrams/candidates', {'schema_version': '1.0', 'request_id': 'val-' + key, 'title': key,
                                                'resources': iris, 'bindings': spec.get('bindings', [])})
        c = next((c for c in cand.get('candidates', []) if c['type_id'] == cid), None)
        r['candidate'] = c
        r['candidate_http'] = st if st != 200 else None
        if 'gap' in spec:
            r['status'], r['finding'], r['reason'] = 'INSUFFICIENT_DATA', 'model_data', spec['gap']
            continue
        definition = {'schema_version': 1, 'diagram_type': cid, 'selection': {'method': 'explicit'},
                      'membership': {'mode': 'live', 'resources': iris}}
        if spec.get('preset'):
            definition['preset'] = spec['preset']
        if spec.get('bindings'):
            definition['bindings'] = spec['bindings']
        body = {'schema_version': '1.0', 'title': f'EuroCom — {key}', 'definition': definition}
        r['request'] = body
        st1, p1 = post('/diagrams/preview', body)
        st2, p2 = post('/diagrams/preview', body)
        if st1 != 200:
            r['status'] = 'NOT_READY' if c and c['readiness']['status'] != 'ready' else 'FAILED'
            r['finding'] = 'core_preview_error'
            r['reason'] = json.dumps(p1)[:600]
            continue
        hits = p1['hits']
        kinds = {}
        for h in hits:
            kinds[h['source']['kind']] = kinds.get(h['source']['kind'], 0) + 1
        drawn = {h['source']['iri'] for h in hits if h['source']['kind'] == 'resource'}
        r.update(diagram_type=p1['diagram_type'], renderer=p1['renderer_version'], revision=p1['source_revision'],
                 digest=p1['canonical_digest'], digest_repeat=p2.get('canonical_digest'), revision_repeat=p2.get('source_revision'),
                 view_iri=p1['view_iri'], size=[p1['width'], p1['height']], hit_kinds=kinds, readiness=p1['readiness'],
                 diagnostics=p1['diagnostics'], selection_records=p1['selection'], not_drawn=[i for i in iris if i not in drawn],
                 checks=svg_checks(p1['svg'], hits), actuals=p1.get('actuals'))
        open(os.path.join(outdir, f'{key}.svg'), 'w').write(p1['svg'])
        json.dump(p1, open(os.path.join(outdir, f'{key}.preview.json'), 'w'), indent=1)
        problems = []
        if p1['diagram_type'] != cid: problems.append('type identity mismatch')
        if p1['source_revision'] != p2.get('source_revision'): r['status'] = 'REVISION_CHANGED'
        elif p1['canonical_digest'] != p2.get('canonical_digest'): problems.append('non-repeatable digest')
        if not r['checks']['svg_nonempty'] or not r['checks']['unique_occurrences'] or r['checks']['bad_bounds']: problems.append('svg checks failed')
        if not drawn: problems.append('no resource drawn')
        r['problems'] = problems
        r.setdefault('status', 'FAILED' if problems else 'CORE_PASS_NATIVE_UNVERIFIED')
        if problems: r['finding'] = 'rendering' if 'svg checks failed' in problems else 'integration'
    json.dump(report, open(os.path.join(outdir, 'report.json'), 'w'), indent=1)
    for r in report:
        print(f"{r['key']:18} {r.get('core_id'):22} {r['status']:28} {r.get('hit_kinds','')} {r.get('problems','') or r.get('reason','')[:150]}")


if __name__ == '__main__':
    main(*sys.argv[1:4])
