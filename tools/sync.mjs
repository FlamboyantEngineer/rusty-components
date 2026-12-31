#!/usr/bin/env node
// Reads the design tokens and glyphs of ui-components (the --ref-* custom properties of its reference
// stylesheet, and the same tokens under its shadcn/ui stylesheet's bridge) and writes them as
// resolved values for the theme crate (RC-THEME-1.1). A real browser resolves every value, so
// color-mix(), oklch(), relative colors and calc() come out exactly as the labs draw them.
//
//   node tools/sync.mjs [--ui-components <path>] [--check]
//
// The checkout defaults to ../ui-components. Writes crates/theme/tokens.json (the record, with
// the source commit), crates/theme/src/generated.rs (the same values as Rust constants) and
// crates/components/src/glyph/generated.rs (the built-in glyphs' path data, RC-GLYPH-1.1) and
// crates/components/src/emoji_picker/generated.txt (the bundled English emoji, RC-EMOJI-PICKER-4.1).
// `--check` writes nothing and fails when a file would change (RC-THEME-1.2).

import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import vm from 'node:vm';
import { join, resolve } from 'node:path';
import { flag, loadChromium, option, root } from './browser.mjs';

const check = flag('check');
const source = resolve(option('ui-components', join(root, '..', 'ui-components')));

const read = (path) => readFileSync(join(source, path), 'utf8');
const files = {
  base: 'labs/reference/base.css',
  shadcnTokens: 'labs/shadcn/tokens.css',
  bridge: 'labs/shadcn/bridge.css',
};
// The glyph modules of ui-components (see Glyphs below): the glyphs beside the paths they draw, and
// the glyphs drawn from several strokes, which the path modules import.
const pathModules = [
  'src/core/glyphs.tsx',
  'src/core/text-glyphs.tsx',
  'src/core/view-glyphs.tsx',
  'src/core/table-glyphs.tsx',
  'src/core/file-glyphs.tsx',
];
const strokeModules = ['src/core/glyph-strokes.ts', 'src/core/file-glyph-strokes.ts'];
// In the order they are evaluated: a module after those it imports from.
const glyphModules = [...strokeModules, ...pathModules];
const css = Object.fromEntries(Object.entries(files).map(([key, path]) => [key, read(path)]));
const commit = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: source, encoding: 'utf8' }).trim();

// Every token the reference stylesheet defines in its root block, in source order.
const rootBlock = css.base.slice(css.base.search(/^:root \{/m));
const names = [];
for (const match of rootBlock.slice(0, rootBlock.search(/^\}/m)).matchAll(/^\s*(--ref-[a-z0-9-]+)\s*:/gm)) {
  if (!names.includes(match[1])) names.push(match[1]);
}

// How each token is read. Composite strokes and easing curves are derived in Rust from the parts
// they name (the focus color, the durations) instead of being parsed here. A token no widget reads
// is left out.
const skipped = new Set([
  '--ref-focus-ring',
  '--ref-focus-ring-thin',
  '--ref-focus-halo',
  '--ref-focus-inset',
  '--ref-dirty-outline',
  '--ref-ease-spin',
  '--ref-script',
  // Nothing in the widgets reads these: the medium and the strong text come from their own fonts,
  // and no overlay dims with the weak scrim.
  '--ref-font-weight-medium',
  '--ref-font-weight-strong',
  '--ref-scrim-weak',
]);
function kindOf(name) {
  if (skipped.has(name)) return null;
  if (name === '--ref-font' || name === '--ref-mono') return 'family';
  if (name === '--ref-shadow') return 'shadow';
  if (/font-weight/.test(name)) return 'number';
  if (/opacity$/.test(name)) return 'number';
  if (/^--ref-duration/.test(name)) return 'seconds';
  if (/^--ref-tint-(subtle|strong|border|solid|text)$|^--ref-tint$/.test(name)) return 'percent';
  if (/font-size|control-height|radius|icon-size|mark-size|spinner-size|indent|scrim-blur/.test(name))
    return 'length';
  return 'color';
}

const flavors = {
  reference: `<style>${css.base}</style>`,
  shadcn: `<style>
    @layer ui-shadcn-tokens, ui-reference, ui-shadcn;
    @layer ui-shadcn-tokens { ${css.shadcnTokens} }
    @layer ui-reference { ${css.base} }
    @layer ui-shadcn { ${css.bridge} }
  </style>`,
};

function resolveTokens(tokens) {
  const probe = document.createElement('div');
  probe.style.position = 'absolute';
  document.body.append(probe);
  // Any CSS color, as 8-bit sRGB channels and alpha, unpremultiplied and clamped to the gamut.
  const rgba = (value) => {
    probe.style.color = `color(from ${value} srgb r g b / alpha)`;
    const text = getComputedStyle(probe).color;
    probe.style.removeProperty('color');
    const channels = text.match(/^color\(srgb ([^)]*)\)$/);
    if (!channels) throw new Error(`${value} resolved to ${text}, not a color`);
    const [r, g, b, a = 1] = channels[1]
      .replace('/', ' ')
      .split(/\s+/)
      .filter(Boolean)
      .map(Number);
    return [r, g, b, a].map((channel) => Math.round(Math.min(1, Math.max(0, channel)) * 255));
  };
  const computed = (property, name) => {
    probe.style.setProperty(property, `var(${name})`);
    const value = getComputedStyle(probe).getPropertyValue(property);
    probe.style.removeProperty(property);
    return value;
  };
  const splitTopLevel = (text) => {
    const parts = [];
    let depth = 0;
    let start = 0;
    for (let index = 0; index < text.length; index += 1) {
      if (text[index] === '(') depth += 1;
      else if (text[index] === ')') depth -= 1;
      else if (text[index] === ',' && depth === 0) {
        parts.push(text.slice(start, index).trim());
        start = index + 1;
      }
    }
    parts.push(text.slice(start).trim());
    return parts;
  };
  const out = {};
  for (const [name, kind] of tokens) {
    const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    if (kind === 'color') out[name] = rgba(`var(${name})`);
    else if (kind === 'length') out[name] = parseFloat(computed('width', name));
    else if (kind === 'number') out[name] = parseFloat(raw);
    // Through a computed property: a token may name another one.
    else if (kind === 'percent') out[name] = parseFloat(computed('opacity', name));
    else if (kind === 'seconds')
      out[name] = raw.endsWith('ms') ? parseFloat(raw) / 1000 : parseFloat(raw);
    else if (kind === 'family')
      out[name] = splitTopLevel(raw).map((family) => family.replaceAll(/^['"]|['"]$/g, ''));
    else if (kind === 'shadow') {
      out[name] = splitTopLevel(computed('box-shadow', name)).map((shadow) => {
        const color = shadow.match(/^[a-z]+\([^)]*\)/)[0];
        const [x, y, blur, spread] = shadow
          .slice(color.length)
          .trim()
          .split(/\s+/)
          .map((length) => parseFloat(length));
        return { color: rgba(color), x, y, blur, spread: spread ?? 0 };
      });
    }
  }
  probe.remove();
  return out;
}

const browser = await loadChromium().launch();
const page = await browser.newPage();
const tokens = names.map((name) => [name, kindOf(name)]).filter(([, kind]) => kind);
const values = {};
for (const [flavor, style] of Object.entries(flavors)) {
  values[flavor] = {};
  for (const theme of ['light', 'dark']) {
    await page.setContent(`<!doctype html><html data-theme="${theme}"><head>${style}</head><body></body></html>`);
    values[flavor][theme] = await page.evaluate(resolveTokens, tokens);
  }
}
await browser.close();

const record = {
  source: { repository: 'FlamboyantEngineer/ui-components', commit, files: [...Object.values(files), ...glyphModules] },
  tokens: Object.fromEntries(tokens),
  values,
};

// Rust: one `Tokens` constant per flavor and theme, fields named after the tokens.
const field = (name) => name.replace(/^--ref-/, '').replaceAll('-', '_');
const rustType = {
  color: 'Rgba8',
  length: 'f32',
  number: 'f32',
  percent: 'f32',
  seconds: 'f32',
  family: "&'static [&'static str]",
  shadow: "&'static [Shadow]",
};
const float = (value) => (Number.isInteger(value) ? `${value}.0` : `${value}`);
const rgba8 = ([r, g, b, a]) => `Rgba8([${r}, ${g}, ${b}, ${a}])`;
const rustValue = (kind, value) => {
  if (kind === 'color') return rgba8(value);
  if (kind === 'family') return `&[${value.map((family) => JSON.stringify(family)).join(', ')}]`;
  if (kind === 'shadow')
    return `&[${value
      .map(
        (shadow) =>
          `Shadow { color: ${rgba8(shadow.color)}, x: ${float(shadow.x)}, y: ${float(shadow.y)}, blur: ${float(shadow.blur)}, spread: ${float(shadow.spread)} }`,
      )
      .join(', ')}]`;
  return float(value);
};
let rust = `// @generated by tools/sync.mjs from ${record.source.repository}@${commit}.
// Do not edit: change the tokens in ui-components and run \`npm run sync\` in tools/.

use crate::tokens::{Rgba8, Shadow};

/// The ui-components commit these values were resolved from.
pub const SOURCE_COMMIT: &str = "${commit}";

/// Every ui-components \`--ref-*\` token the theme reads, resolved for one flavor and theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
`;
for (const [name, kind] of tokens) rust += `    /// \`${name}\`\n    pub ${field(name)}: ${rustType[kind]},\n`;
rust += '}\n';
for (const [flavor, themes] of Object.entries(values)) {
  for (const [theme, set] of Object.entries(themes)) {
    rust += `\n/// The ${flavor} stylesheet's ${theme} theme.\npub const ${flavor.toUpperCase()}_${theme.toUpperCase()}: Tokens = Tokens {\n`;
    for (const [name, kind] of tokens) rust += `    ${field(name)}: ${rustValue(kind, set[name])},\n`;
    rust += '};\n';
  }
}

// Glyphs: every path of the modules that keep one beside the glyph it draws, with the notice of the
// icons the first one carries, and the glyphs drawn from several strokes of their own width, dashes
// and colors (the two `*-strokes.ts`). Each module is evaluated with its types stripped and
// what the ones before it export in place of its imports (the stroke modules first, because the
// path modules draw from them), so paths built from another path resolve.
// Then the provider names the modules give their glyphs (RC-GLYPH-2).
const { stripTypeScriptTypes } = await import('node:module');
const notice = read('src/core/glyphs.tsx')
  .split(/^import/m, 1)[0]
  .split('\n')
  .filter((line) => line.startsWith('//'))
  .join('\n');
const glyphScope = vm.createContext({ createGlyph: () => null });
const glyphValues = {};
for (const path of glyphModules) {
  const text = stripTypeScriptTypes(read(path)).replaceAll(/^import[^;]*;/gm, '');
  const names = Array.from(text.matchAll(/^export const ([a-zA-Z0-9]+)\b/gm), ([, name]) => name);
  const script = text.replaceAll(/^export const/gm, 'const').replaceAll(/^export [^;]*;/gm, '');
  const values = vm.runInContext(`(() => { ${script}\nreturn { ${names.join(', ')} }; })()`, glyphScope);
  Object.assign(glyphScope, values);
  Object.assign(glyphValues, values);
}
const pascal = (name) => name[0].toUpperCase() + name.slice(1);
// The strokes come first in evaluation, last in the list.
const listed = Object.entries(glyphValues).filter(([name]) => !name.endsWith('Glyph'));
const ofPath = (name) => name.endsWith('Path');
listed.sort(([a], [b]) => Number(ofPath(b)) - Number(ofPath(a)));
const glyphs = listed.map(([name, value]) => {
  if (name.endsWith('Path') && typeof value === 'string') {
    return { name: pascal(name.slice(0, -4)), source: name, strokes: [{ d: value }], single: true };
  }
  if (name.endsWith('Strokes') && Array.isArray(value)) {
    return { name: pascal(name.slice(0, -7)), source: name, strokes: value, single: false };
  }
  throw new Error(`${name} is neither a path nor a list of strokes`);
});
const variants = new Set();
for (const glyph of glyphs) {
  if (variants.has(glyph.name)) throw new Error(`Two glyphs are named ${glyph.name}`);
  variants.add(glyph.name);
}
const bySource = new Map(glyphs.map((glyph) => [glyph.source, glyph]));
const named = [];
for (const path of pathModules) {
  for (const [, name, from, cap] of read(path).matchAll(
    /createGlyph\(\s*'([a-z0-9-]+)',\s*([a-zA-Z0-9]+)(?:,\s*'(butt)')?\s*,?\s*\)/g,
  )) {
    const glyph = bySource.get(from);
    if (!glyph) throw new Error(`${path}: '${name}' draws ${from}, which is not a synced glyph`);
    if (cap) glyph.butt = true;
    named.push([name, glyph.name]);
  }
}
const typeNames = [...read('src/core/glyph-types.ts').matchAll(/^\s*\| '([a-z0-9-]+)'/gm)].map(([, name]) => name);
const missingNames = typeNames.filter((name) => !named.some(([key]) => key === name));
if (missingNames.length > 0) throw new Error(`Glyph names without a glyph: ${missingNames.join(', ')}`);
// Extra 24px outline paths, under the same Tailwind Labs MIT notice as the UI glyphs.
// https://github.com/tailwindlabs/heroicons/tree/v2.2.0/optimized/24/outline
const extraOutlines = {
  'backward': 'M21 16.811c0 .864-.933 1.406-1.683.977l-7.108-4.061a1.125 1.125 0 0 1 0-1.954l7.108-4.061A1.125 1.125 0 0 1 21 8.689v8.122ZM11.25 16.811c0 .864-.933 1.406-1.683.977l-7.108-4.061a1.125 1.125 0 0 1 0-1.954l7.108-4.061a1.125 1.125 0 0 1 1.683.977v8.122Z',
  'forward': 'M3 8.689c0-.864.933-1.406 1.683-.977l7.108 4.061a1.125 1.125 0 0 1 0 1.954l-7.108 4.061A1.125 1.125 0 0 1 3 16.811V8.69ZM12.75 8.689c0-.864.933-1.406 1.683-.977l7.108 4.061a1.125 1.125 0 0 1 0 1.954l-7.108 4.061a1.125 1.125 0 0 1-1.683-.977V8.69Z',
  'arrow-path-rounded-square': 'M19.5 12c0-1.232-.046-2.453-.138-3.662a4.006 4.006 0 0 0-3.7-3.7 48.678 48.678 0 0 0-7.324 0 4.006 4.006 0 0 0-3.7 3.7c-.017.22-.032.441-.046.662M19.5 12l3-3m-3 3-3-3m-12 3c0 1.232.046 2.453.138 3.662a4.006 4.006 0 0 0 3.7 3.7 48.656 48.656 0 0 0 7.324 0 4.006 4.006 0 0 0 3.7-3.7c.017-.22.032-.441.046-.662M4.5 12l3 3m-3-3-3 3',
  'wrench-screwdriver': 'M11.42 15.17 17.25 21A2.652 2.652 0 0 0 21 17.25l-5.877-5.877M11.42 15.17l2.496-3.03c.317-.384.74-.626 1.208-.766M11.42 15.17l-4.655 5.653a2.548 2.548 0 1 1-3.586-3.586l6.837-5.63m5.108-.233c.55-.164 1.163-.188 1.743-.14a4.5 4.5 0 0 0 4.486-6.336l-3.276 3.277a3.004 3.004 0 0 1-2.25-2.25l3.276-3.276a4.5 4.5 0 0 0-6.336 4.486c.091 1.076-.071 2.264-.904 2.95l-.102.085m-1.745 1.437L5.909 7.5H4.5L2.25 3.75l1.5-1.5L7.5 4.5v1.409l4.26 4.26m-1.745 1.437 1.745-1.437m6.615 8.206L15.75 15.75M4.867 19.125h.008v.008h-.008v-.008Z',
  'play-circle': 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM15.91 11.672a.375.375 0 0 1 0 .656l-5.603 3.113a.375.375 0 0 1-.557-.328V8.887c0-.286.307-.466.557-.327l5.603 3.112Z',
  'cube': 'm21 7.5-9-5.25L3 7.5m18 0-9 5.25m9-5.25v9l-9 5.25M3 7.5l9 5.25M3 7.5v9l9 5.25m0-9v9',
  'cpu-chip': 'M8.25 3v1.5M4.5 8.25H3m18 0h-1.5M4.5 12H3m18 0h-1.5m-15 3.75H3m18 0h-1.5M8.25 19.5V21M12 3v1.5m0 15V21m3.75-18v1.5m0 15V21m-9-1.5h10.5a2.25 2.25 0 0 0 2.25-2.25V6.75a2.25 2.25 0 0 0-2.25-2.25H6.75A2.25 2.25 0 0 0 4.5 6.75v10.5a2.25 2.25 0 0 0 2.25 2.25Zm.75-12h9v9h-9v-9Z',
  'lock-open': 'M13.5 10.5V6.75a4.5 4.5 0 1 1 9 0v3.75M3.75 21.75h10.5a2.25 2.25 0 0 0 2.25-2.25v-6.75a2.25 2.25 0 0 0-2.25-2.25H3.75a2.25 2.25 0 0 0-2.25 2.25v6.75a2.25 2.25 0 0 0 2.25 2.25Z',
  'cursor-arrow-rays': 'M15.042 21.672 13.684 16.6m0 0-2.51 2.225.569-9.47 5.227 7.917-3.286-.672ZM12 2.25V4.5m5.834.166-1.591 1.591M20.25 10.5H18M7.757 14.743l-1.59 1.59M6 10.5H3.75m4.007-4.243-1.59-1.59',
  'microphone': 'M12 18.75a6 6 0 0 0 6-6v-1.5m-6 7.5a6 6 0 0 1-6-6v-1.5m6 7.5v3.75m-3.75 0h7.5M12 15.75a3 3 0 0 1-3-3V4.5a3 3 0 1 1 6 0v8.25a3 3 0 0 1-3 3Z',
};
for (const [key, d] of Object.entries(extraOutlines)) {
  const source = key.replace(/-([a-z])/g, (_, letter) => letter.toUpperCase()) + 'Path';
  const name = pascal(source.slice(0, -4));
  if (!variants.has(name)) glyphs.push({ name, source, strokes: [{ d }], heroicon: key });
  if (!named.some(([id]) => id === key)) named.push([key, name]);
}

const glyphColor = (value) => {
  if (value === undefined) return 'None';
  const hex = /^#([0-9a-f]{6})$/i.exec(value);
  if (!hex) throw new Error(`Glyph color ${value} is not #rrggbb`);
  const [r, g, b] = [0, 2, 4].map((at) => Number.parseInt(hex[1].slice(at, at + 2), 16));
  return `Some(Color32::from_rgb(${r}, ${g}, ${b}))`;
};
const optionalFloat = (value) => (value === undefined ? 'None' : `Some(${float(value)})`);
const strokeRust = (stroke) => {
  const dashes = stroke.dashArray === undefined ? [] : stroke.dashArray.split(/[\s,]+/).map(Number);
  return `GlyphStroke { d: ${JSON.stringify(stroke.d)}, width: ${optionalFloat(stroke.strokeWidth)}, dashes: &[${dashes.map(float).join(', ')}], dash_offset: ${float(stroke.dashOffset ?? 0)}, color: ${glyphColor(stroke.color)}, fill: ${glyphColor(stroke.fill)}, opacity: ${float(stroke.opacity ?? 1)} }`;
};
let glyphRust = `// @generated by tools/sync.mjs from
// ${glyphModules.map((path) => `\`${path}\``).join(',\n// ')} of
// ${record.source.repository}@${commit} and
// tailwindlabs/heroicons@v2.2.0 (additional 24px outline icons). Do not edit.
//
${notice.replaceAll('createGlyph', 'Glyph::paint')}

use egui::Color32;

use super::GlyphStroke;

/// A built-in or custom glyph: a 24 by 24 outline icon drawn with a 1.5 stroke, or one
/// drawn from several strokes of their own width, dashes and colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    /// A name and an SVG path drawn with the widget's stroke and color.
    Outline(&'static str, &'static str),
    /// A bytes URI and an encoded image drawn in its original colors.
    Image(&'static str, &'static [u8]),
${glyphs.map(({ name, source, heroicon }) => heroicon
  ? `    /// Heroicons 2.2 outline: \`${heroicon}\`.\n    ${name},`
  : `    /// ui-components' \`${source.replace(/(Path|Strokes)$/, '')}\`.\n    ${name},`).join('\n')}
}

impl Glyph {
    /// Every built-in glyph, in source order.
    pub const ALL: [Self; ${glyphs.length}] = [${glyphs.map(({ name }) => `Self::${name}`).join(', ')}];

    /// The provider names of ui-components' \`GlyphName\` followed by additional Heroicons.
    pub const NAMED: [(&'static str, Self); ${named.length}] = [
${named.map(([key, name]) => `        (${JSON.stringify(key)}, Self::${name}),`).join('\n')}
    ];

    /// The built-in strokes (empty for custom artwork), on a 24 by 24 view box.
    pub fn strokes(self) -> &'static [GlyphStroke] {
        match self {
            Self::Outline(..) | Self::Image(..) => &[],
${glyphs.map(({ name, strokes }) => `            Self::${name} => const { &[${strokes.map(strokeRust).join(', ')}] },`).join('\n')}
        }
    }

    /// The glyph's camel-case name without the \`Path\` or \`Strokes\` suffix.
    pub fn name(self) -> &'static str {
        match self {
            Self::Outline(name, _) | Self::Image(name, _) => name,
${glyphs.map(({ name, source }) => `            Self::${name} => "${source.replace(/(Path|Strokes)$/, '')}",`).join('\n')}
        }
    }

    /// Whether the glyph is drawn from strokes of its own colors, the same in every theme.
    pub fn is_full_color(self) -> bool {
        matches!(self, Self::Image(..) | ${glyphs.filter(({ strokes }) => strokes.some((stroke) => stroke.color !== undefined)).map(({ name }) => `Self::${name}`).join(' | ') || 'Self::Check if false'})
    }

    /// Whether the glyph's strokes end square (\`butt\`) rather than round.
    pub fn has_butt_caps(self) -> bool {
        matches!(self, ${glyphs.filter(({ butt }) => butt).map(({ name }) => `Self::${name}`).join(' | ')})
    }
}
`;

// The bundled English emoji: ui-components' compact Emojibase text, one emoji a line
// (RC-EMOJI-PICKER-4.1). The module holds one string literal; a fresh context evaluates only it.
const emojiModule = read('src/components/emoji-picker/emoji-data.ts');
const emojiLiteral = emojiModule.slice(emojiModule.indexOf('=', emojiModule.indexOf('compactEmojiData')) + 1);
const emojiText = vm.runInNewContext(emojiLiteral.trim().replace(/;\s*$/, ''), {});
if (typeof emojiText !== 'string' || !emojiText.includes('|')) {
  throw new Error('src/components/emoji-picker/emoji-data.ts no longer holds compactEmojiData');
}
const emojiGenerated = `# Generated by tools/sync.mjs from ui-components@${commit} (emoji-data.ts, Emojibase, MIT). Do not edit.\n${emojiText}\n`;

const outputs = {
  [join(root, 'crates/components/src/emoji_picker/generated.txt')]: emojiGenerated,
  [join(root, 'crates/components/src/glyph/generated.rs')]: glyphRust,
  [join(root, 'crates/theme/tokens.json')]: `${JSON.stringify(record, null, 2)}\n`,
  [join(root, 'crates/theme/src/generated.rs')]: rust,
};
let stale = false;
for (const [path, text] of Object.entries(outputs)) {
  if (check) {
    let current = '';
    try {
      current = readFileSync(path, 'utf8');
    } catch {}
    // The commit may move while the values stay; only the values must match.
    const strip = (value) => value.replaceAll(/[0-9a-f]{40}/g, '');
    if (strip(current) !== strip(text)) {
      stale = true;
      console.error(`${path} is out of date with ${source}; run npm run sync in tools/.`);
    }
  } else writeFileSync(path, text);
}
if (stale) process.exit(1);
if (!check) console.log(`Wrote ${tokens.length} tokens from ui-components@${commit.slice(0, 7)}.`);
