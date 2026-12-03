"""Write the DAF 7 icons of the EuroCom classes as Rust data for the type decorators.

Each icon is Dafrion's DAF 7 vector icon (assets/icons/vector, imported from DAF 7.0.0 Beta 10;
EPL-2.0, as DigitalRust): a 24 by 24 drawing whose rects, circles, ellipses and paths become SVG
path data, each with its own fill, stroke, stroke width and dash, so the decorator draws it as
vectors. DAF 7 tints an icon's body with a pale fill meant for a light element; those tints are
left out so the icon is transparent inside on any theme, as Dafrion frames it. Solid fills that
draw part of the icon (a dot, a bar) are kept. The name is the stereotype's DAF metatype, else the
icon's title.

Usage: emit_icons.py <Dafrion notation dir, e.g. models/metamodels/daf/7.0.0-beta.7/notation> <examples/eurocom dir>
"""
import json, os, re, sys
import xml.etree.ElementTree as ET

SVG = '{http://www.w3.org/2000/svg}'


def num(v):
    return float(v) if v else 0.0


def rgba(colour):
    """`#RRGGBB` as 0xRRGGBBAA; `none` or missing as 0, not painted."""
    if not colour or colour == 'none':
        return 0
    c = colour.lstrip('#')
    if len(c) == 3:
        c = ''.join(ch * 2 for ch in c)
    return int(c, 16) << 8 | 0xFF


def tint(colour):
    """A pale body tint (a light fill), not part of the drawing."""
    c = rgba(colour) >> 8
    r, g_, b = c >> 16, (c >> 8) & 0xFF, c & 0xFF
    return rgba(colour) != 0 and (0.2126 * r + 0.7152 * g_ + 0.0722 * b) / 255 > 0.75


def g(v):
    return ('%.3f' % v).rstrip('0').rstrip('.')


def path_of(e):
    """An element's outline as SVG path data; `None` for anything that draws nothing."""
    tag, a = e.tag[len(SVG):], e.attrib
    if tag == 'path':
        return a['d']
    if tag == 'rect':
        x, y, w, h = (num(a.get(k)) for k in ('x', 'y', 'width', 'height'))
        r = min(num(a.get('rx') or a.get('ry')), w / 2, h / 2)
        if r <= 0:
            return 'M%s %sH%sV%sH%sZ' % (g(x), g(y), g(x + w), g(y + h), g(x))
        arc = 'A%s %s 0 0 1 ' % (g(r), g(r))
        return ('M%s %sH%s' % (g(x + r), g(y), g(x + w - r)) + arc + '%s %sV%s' % (g(x + w), g(y + r), g(y + h - r))
                + arc + '%s %sH%s' % (g(x + w - r), g(y + h), g(x + r)) + arc + '%s %sV%s' % (g(x), g(y + h - r), g(y + r))
                + arc + '%s %sZ' % (g(x + r), g(y)))
    if tag in ('circle', 'ellipse'):
        cx, cy = num(a.get('cx')), num(a.get('cy'))
        rx, ry = num(a.get('r') or a.get('rx')), num(a.get('r') or a.get('ry'))
        arc = 'A%s %s 0 1 0 ' % (g(rx), g(ry))
        return 'M%s %s' % (g(cx - rx), g(cy)) + arc + '%s %s' % (g(cx + rx), g(cy)) + arc + '%s %sZ' % (g(cx - rx), g(cy))
    return None


def parts(svg_path):
    root = ET.parse(svg_path).getroot()
    base = {k: root.get(k) for k in ('fill', 'stroke', 'stroke-width')}
    out = []
    for e in root.iter():
        d = path_of(e) if e is not root and e.tag.startswith(SVG) else None
        if d is None:
            continue
        width = num(e.get('stroke-width', base['stroke-width']) or '1')
        fill = e.get('fill', base['fill'])
        stroke = rgba(e.get('stroke', base['stroke']))
        fill = 0 if tint(fill) else rgba(fill)
        if fill or stroke:
            out.append((d, fill, stroke, width, e.get('stroke-dasharray') is not None))
    return (root.findtext(SVG + 'title') or '').strip(), out


def main(notation, examples):
    classes = sorted({c for f in ('data.rs', 'legacy.rs') for c in re.findall(r'class: "(\w+)"', open(os.path.join(examples, f)).read())})
    defs = {d['stereotype']: d for d in json.load(open(os.path.join(notation, 'definitions.json')))['definitions']}
    vectors = os.path.join(notation, 'assets', 'icons', 'vector')
    out = ["// @generated from Dafrion's DAF 7 vector icons (models/metamodels/daf/7.0.0-beta.7/notation/assets/icons/vector,",
           '// imported from DAF 7.0.0 Beta 10; EPL-2.0); do not edit.',
           '// Regenerate with clients/dionysus-ui-rune/evidence/eurocom/tools/emit_icons.py.', '',
           '/// One part of an icon: SVG path data on a 24 by 24 grid, fill and stroke as 0xRRGGBBAA (0: not',
           '/// painted), stroke width in grid units, and whether the stroke is dashed.',
           "pub type Part = (&'static str, u32, u32, f32, bool);", '',
           '/// (DAF class, type name, parts)',
           "pub const ICONS: &[(&str, &str, &[Part])] = &["]
    missing = []
    for c in classes:
        f = os.path.join(vectors, c + '.svg')
        if not os.path.exists(f):
            missing.append(c)
            continue
        title, ps = parts(f)
        name = (defs.get(c) or {}).get('metatype') or re.sub(r'\s*\(.*\)\s*$', '', title) or c
        body = ', '.join('("%s", 0x%08x, 0x%08x, %s, %s)' % (d, fi, st, repr(float(w)), 'true' if da else 'false') for d, fi, st, w, da in ps)
        out.append('    ("%s", "%s", &[%s]),' % (c, name, body))
    out.append('];')
    open(os.path.join(examples, 'icons.rs'), 'w').write('\n'.join(out) + '\n')
    print(len(classes) - len(missing), 'icons; without a DAF 7 icon:', ', '.join(missing) or 'none')


if __name__ == '__main__':
    main(*sys.argv[1:3])
