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
import { createRequire } from 'node:module';
import vm from 'node:vm';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const option = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index === -1 ? fallback : args[index + 1];
};
const check = args.includes('--check');
const source = resolve(option('ui-components', join(root, '..', 'ui-components')));

// Playwright is preinstalled globally in agent containers and installed by `npm ci` in tools/.
const require = createRequire(join(root, 'tools', 'package.json'));
const { chromium } = require('playwright');

const read = (path) => readFileSync(join(source, path), 'utf8');
const files = {
  base: 'labs/reference/base.css',
  shadcnTokens: 'labs/shadcn/tokens.css',
  bridge: 'labs/shadcn/bridge.css',
};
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
  if (/^--ref-tint-(subtle|strong|border|solid)$|^--ref-tint$/.test(name)) return 'percent';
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
    else if (kind === 'percent') out[name] = parseFloat(raw) / 100;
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

const browser = await chromium.launch();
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
  source: { repository: 'FlamboyantEngineer/ui-components', commit, files: [...Object.values(files), 'src/core/glyph-paths.ts', 'src/core/file-glyph-paths.ts'] },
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

// Glyphs: every path of src/core/glyph-paths.ts, with the notice of the icons it carries, then the
// file-type badges of src/core/file-glyph-paths.ts, the text and tabular glyphs of
// src/core/tabular-glyph-paths.ts, and the glyphs drawn from several strokes of their own width,
// dashes and colors (src/core/glyph-strokes.ts, src/core/file-glyph-strokes.ts). The modules are
// evaluated together with their types stripped, so paths built from another path resolve.
// Then the provider names of src/core/glyphs.tsx and src/core/drawn-glyphs.tsx (RC-GLYPH-2).
const glyphModules = [
  'src/core/glyph-paths.ts',
  'src/core/file-glyph-paths.ts',
  'src/core/tabular-glyph-paths.ts',
  'src/core/glyph-strokes.ts',
  'src/core/file-glyph-strokes.ts',
];
const { stripTypeScriptTypes } = await import('node:module');
const glyphSource = read(glyphModules[0]);
const notice = glyphSource
  .slice(0, glyphSource.indexOf('\nexport const'))
  .split('\n')
  .filter((line) => line.startsWith('//'))
  .join('\n');
const exported = [];
let glyphScript = '';
for (const path of glyphModules) {
  const text = stripTypeScriptTypes(read(path)).replaceAll(/^import[^;]*;/gm, '');
  for (const [, name] of text.matchAll(/^export const ([a-zA-Z0-9]+)\b/gm)) exported.push(name);
  glyphScript += `${text.replaceAll(/^export const/gm, 'const')}\n`;
}
const glyphValues = vm.runInNewContext(`${glyphScript}\n({ ${exported.join(', ')} })`, {});
const pascal = (name) => name[0].toUpperCase() + name.slice(1);
const glyphs = exported.map((name) => {
  const value = glyphValues[name];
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
for (const path of ['src/core/glyphs.tsx', 'src/core/drawn-glyphs.tsx']) {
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
  return `GlyphStroke { d: ${JSON.stringify(stroke.d)}, width: ${optionalFloat(stroke.strokeWidth)}, dashes: &[${dashes.map(float).join(', ')}], dash_offset: ${float(stroke.dashOffset ?? 0)}, color: ${glyphColor(stroke.color)}, fill: ${glyphColor(stroke.fill)} }`;
};
let glyphRust = `// @generated by tools/sync.mjs from ${glyphModules.map((path) => `\`${path}\``).join(', ')},
// \`src/core/glyphs.tsx\` and \`src/core/drawn-glyphs.tsx\` of
// ${record.source.repository}@${commit}. Do not edit.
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
${glyphs.map(({ name, source }) => `    /// ui-components' \`${source.replace(/(Path|Strokes)$/, '')}\`.\n    ${name},`).join('\n')}
}

impl Glyph {
    /// Every built-in glyph, in source order.
    pub const ALL: [Self; ${glyphs.length}] = [${glyphs.map(({ name }) => `Self::${name}`).join(', ')}];

    /// Every provider name of ui-components' \`GlyphName\` with the glyph it draws, in source order.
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

    /// The glyph's name, as ui-components exports it, without the \`Path\` or \`Strokes\` suffix.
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
