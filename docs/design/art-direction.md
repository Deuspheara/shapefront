# Art direction

**Core idea:** a grey world is being reclaimed by colour. Colour = restoration = the persistent visual reward.

## Shape language
- Units are **procedural SDF geometry** (circle, square, triangle, arrowhead, dot-ring, hexagon, pentagon, diamond). **Never generated sprites.**
- Flat fills, a thin lighter rim, soft drop shadow. No textures on units. Squash-and-stretch gaits are procedural.
- Each shape has a distinct silhouette that is readable at 4 px.

## Palette
- World baseline: desaturated warm greys (`#2b2b2e`, `#4a4a4f`, `#8d8d92`, `#c9c9cc`).
- Player colour starts as a single hue and gains saturation as the campaign proceeds (restoration). Acts shift the palette: Act1 coral, Act2 amber, Act3 teal, Act4 violet, Act5 full spectrum.
- Enemy "grey" army: neutral cool grey with slight tint per commander.
- **Colourblind-safe sets** (deuteranopia, protanopia, tritanopia): team colours differ in luminance and outline style as well as hue. Custom colours allowed.

## Lighting / texture
- Soft top-left key light on the board; vignette for last stand; bloom reserved for high-significance events only (juice budget).
- Backgrounds: paper-like fine grain at <=5% opacity, no photo textures.

## Generated art (illustrations only)
Allowed: card illustrations, key art, banners, capsule art. Not allowed: unit sprites, UI icons, logos. Every generated asset needs a provenance JSON and `approved: true` after human review (see TRA-67/68). Steam AI-content disclosure is prepared in TRA-69.

### Style prefix for asset-gen
`flat vector illustration, geometric shapes only, grey world being reclaimed by saturated colour, soft paper grain, subtle rim light, limited palette, no text, no logos, no real-world brands, no human faces`
