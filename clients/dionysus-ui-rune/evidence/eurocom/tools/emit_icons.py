"""Write the DAF stereotype icons of the EuroCom classes as Rust data for the type decorators.

Each icon is Dafrion's 16 by 16 SVG (rebuilt losslessly from the DAF profile bitmaps; EPL-2.0,
as DigitalRust), kept as its filled cells; the name is the stereotype's DAF metatype.
Usage: emit_icons.py <Dafrion notation dir, e.g. models/metamodels/daf/7.0/notation> <examples/eurocom dir>
"""
import json, os, re, sys

rs = lambda s: json.dumps(s, ensure_ascii=False)
RECT = re.compile(r'<rect x="(\d+)" y="(\d+)" width="(\d+)" height="(\d+)" fill="#([0-9a-f]{6})"(?: fill-opacity="([0-9.]+)")?')


def main(notation, examples):
    classes = sorted({c for f in ('data.rs', 'legacy.rs') for c in re.findall(r'class: "(\w+)"', open(os.path.join(examples, f)).read())})
    defs = {d['stereotype']: d for d in json.load(open(os.path.join(notation, 'definitions.json')))['definitions']}
    out = ['// @generated from the DAF notation icons in Dafrion (models/metamodels/daf/7.0/notation); do not edit.',
           '// Regenerate with clients/dionysus-ui-rune/evidence/eurocom/tools/emit_icons.py.', '',
           '/// An icon\'s 16 by 16 cells as (x, y, w, h, 0xRRGGBBAA).',
           'pub type Cells = &\'static [(u8, u8, u8, u8, u32)];', '',
           '/// (DAF class, metatype, cells)',
           'pub const ICONS: &[(&str, &str, Cells)] = &[']
    missing = []
    for c in classes:
        d = defs.get(c)
        if not d or not d.get('icon'):
            missing.append(c)
            continue
        # The 16 by 16 pixel icon; some definitions point at a vector drawing instead.
        pixel = os.path.join(notation, 'assets', 'icons', 'svg', c + '.svg')
        svg = open(pixel if os.path.exists(pixel) else os.path.join(notation, d['icon'])).read()
        cells = ['(%s, %s, %s, %s, 0x%s%02x)' % (x, y, w, h, rgb, round(float(a or 1) * 255)) for x, y, w, h, rgb, a in RECT.findall(svg)]
        if not cells:
            missing.append(c)
            continue
        out.append('    (%s, %s, &[%s]),' % (rs(c), rs(d['metatype'] or c), ', '.join(cells)))
    out.append('];')
    open(os.path.join(examples, 'icons.rs'), 'w').write('\n'.join(out) + '\n')
    print(len(classes) - len(missing), 'icons; without one:', ', '.join(missing) or 'none')


if __name__ == '__main__':
    main(*sys.argv[1:3])
