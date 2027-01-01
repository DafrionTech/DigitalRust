# Galileo inside a Rune window: the proof for ADR-037

Not product code, in no workspace, and not meant for `main`. It is the program behind the Evidence section of
[ADR-037](../../docs/adr/ADR-037-base-map.md): Galileo at `6bd45868` draws into a texture on Rune's own device
(`c8424ac`), one wgpu (30.0.2), shown in an `El::effect` slot by a `Compositor`, in colours mixed from the theme.

As committed it ran headless only, on tiles unpacked from an older pack (`pmap:kind` names, basemap schema 3).
A schema 4 pack such as Nova Scotia needs the schema 4 layer and field names in `style`.

```bash
cargo build --release --locked
TILES=<folder of z/x/y.mvt> THEME=dafrion DARK=1 target/release/galileo-in-rune --snap map.png --settle
```

Map data © OpenStreetMap contributors (ODbL).
