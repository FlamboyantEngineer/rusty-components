#!/usr/bin/env node
// Screenshots the web labs and writes a self-contained HTML showcase (specs/LABS.md, Tools and process): every lab in
// light and dark (and both stylesheets with --flavors), images embedded as WebP data URIs, each
// opening larger on click.
//
//   tools/build-web.sh
//   node tools/showcase.mjs --out <file.html> [--labs button,select] [--flavors] [--title <text>]
//                           [--note <text>] [--interact <script.mjs>]
//
// --interact names a module whose default export `async (page, lab) => void` runs before each
// screenshot, to open a menu or hover a button. Its points are those of a page without the lab's
// outline, which `--interact` hides, unless the module exports `outline = true`. A lab whose
// picture the script's input does not change is named at the end, and the run fails. Screenshots
// land in dist/shots/ too.

import { createServer } from 'node:http';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(root, 'tools', 'package.json'));
const { chromium } = require('playwright');

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index === -1 ? fallback : args[index + 1];
};
const allLabs = [
  'button', 'link', 'badge', 'checkbox', 'switch', 'segmented-choice', 'tabs', 'tooltip', 'menu',
  'dropdown-menu', 'context-menu', 'menubar', 'select', 'input', 'text-field', 'number-field', 'progress', 'shortcut', 'separator',
  'tokens', 'glyphs',
  'breadcrumb', 'overflow-list', 'navigation-menu', 'action-row', 'zoom-control', 'drag-handle',
  'trace', 'reaction-bar', 'list-row', 'list-view', 'card', 'card-grid', 'attribution', 'combobox',
  'combobox-field', 'select-field', 'select-tree-field', 'date-time-field', 'multi-date-field', 'relative-date-field', 'period-field', 'time-zone-field', 'color-field', 'cascader-field', 'people-picker', 'file-upload', 'file-field', 'signature-pad', 'asset-picker', 'timeline', 'calendar-view', 'board', 'dashboard-grid', 'relation-matrix', 'table', 'table-rows', 'pivot-table',
];
const labs = option('labs', allLabs.join(',')).split(',');
const flavors = args.includes('--flavors') ? ['reference', 'shadcn'] : ['reference'];
const out = resolve(option('out', join(root, 'dist', 'showcase.html')));
const title = option('title', 'rusty-components labs');
const note = option('note', '');
const interactPath = option('interact', null);
const script = interactPath ? await import(pathToFileURL(resolve(interactPath)).href) : null;
const outline = !script || script.outline === true ? 'on' : 'off';
/** Counts what a script presses, moves and types on `page`. */
function countInput(page) {
  const input = { count: 0 };
  for (const [device, names] of [[page.mouse, ['click', 'move', 'wheel']], [page.keyboard, ['press', 'type']]]) {
    for (const name of names) {
      const act = device[name].bind(device);
      device[name] = (...args) => {
        input.count += 1;
        return act(...args);
      };
    }
  }
  return input;
}
const width = Number(option('width', '1100'));
const height = Number(option('height', '1300'));

const web = join(root, 'dist', 'web');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const server = createServer((request, response) => {
  const path = join(web, new URL(request.url, 'http://x').pathname.replace(/^\/$/, '/index.html'));
  try {
    const body = readFileSync(path);
    response.writeHead(200, { 'content-type': types[extname(path)] ?? 'application/octet-stream' });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((done) => server.listen(0, '127.0.0.1', done));
const base = `http://127.0.0.1:${server.address().port}/`;

const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
const shots = [];
const untouched = [];
const shotDir = join(root, 'dist', 'shots');
mkdirSync(shotDir, { recursive: true });
for (const lab of labs) {
  for (const flavor of flavors) {
    for (const theme of ['light', 'dark']) {
      const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1 });
      const errors = [];
      page.on('pageerror', (error) => errors.push(String(error)));
      page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
      await page.goto(`${base}index.html?lab=${lab}&theme=${theme}&flavor=${flavor}&outline=${outline}`);
      await page.waitForTimeout(2500);
      const before = script && (await page.screenshot());
      const input = countInput(page);
      await script?.default(page, lab);
      await page.waitForTimeout(400);
      const png = await page.screenshot();
      if (input.count > 0 && before?.equals(png)) untouched.push(`${lab} ${flavor} ${theme}`);
      writeFileSync(join(shotDir, `${lab}-${flavor}-${theme}.png`), png);
      // WebP through the browser's own encoder keeps the showcase small.
      const webp = await page.evaluate(async (data) => {
        const image = new Image();
        image.src = `data:image/png;base64,${data}`;
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = image.width;
        canvas.height = image.height;
        canvas.getContext('2d').drawImage(image, 0, 0);
        return canvas.toDataURL('image/webp', 0.8);
      }, png.toString('base64'));
      if (errors.length) console.error(`${lab} ${flavor} ${theme}:`, errors.join('\n'));
      shots.push({ lab, flavor, theme, src: webp });
      await page.close();
      console.log(`shot ${lab} ${flavor} ${theme}`);
    }
  }
}
await browser.close();
server.close();

const escape = (text) => text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const rows = labs
  .map((lab) => {
    const cells = shots
      .filter((shot) => shot.lab === lab)
      .map(
        (shot) =>
          `<figure><img src="${shot.src}" alt="${escape(`${lab}, ${shot.flavor}, ${shot.theme}`)}" loading="lazy"><figcaption>${escape(`${shot.flavor} · ${shot.theme}`)}</figcaption></figure>`,
      )
      .join('');
    return `<section><h2>${escape(lab)}</h2><div class="grid">${cells}</div></section>`;
  })
  .join('\n');
writeFileSync(
  out,
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<style>
  :root { color-scheme: light dark; font: 14px/1.5 system-ui, sans-serif; }
  body { margin: 0 auto; padding: 24px; max-width: 1400px; }
  h1 { font-size: 22px; margin: 0 0 4px; } h2 { font-size: 16px; margin: 28px 0 8px; }
  p.note { color: GrayText; margin: 0 0 16px; white-space: pre-wrap; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 12px; }
  figure { margin: 0; } figcaption { color: GrayText; font-size: 12px; }
  img { width: 100%; border: 1px solid #8884; border-radius: 6px; cursor: zoom-in; display: block; }
  #box { position: fixed; inset: 0; background: #000c; display: none; align-items: start; justify-content: center; overflow: auto; cursor: zoom-out; }
  #box.open { display: flex; } #box img { width: auto; max-width: none; border: 0; border-radius: 0; cursor: zoom-out; }
</style></head><body>
<h1>${escape(title)}</h1>${note ? `<p class="note">${escape(note)}</p>` : ''}
${rows}
<div id="box" role="dialog" aria-label="Enlarged screenshot"><img alt=""></div>
<script>
  const box = document.getElementById('box');
  const big = box.querySelector('img');
  document.querySelectorAll('figure img').forEach((img) => img.addEventListener('click', () => { big.src = img.src; big.alt = img.alt; box.classList.add('open'); }));
  box.addEventListener('click', () => box.classList.remove('open'));
  addEventListener('keydown', (event) => { if (event.key === 'Escape') box.classList.remove('open'); });
</script></body></html>
`,
);
console.log(`Wrote ${out} (${shots.length} screenshots).`);
if (untouched.length) {
  console.error(`${interactPath} changed nothing on: ${untouched.join(', ')}`);
  process.exitCode = 1;
}
