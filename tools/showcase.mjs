#!/usr/bin/env node
// Screenshots the web labs and writes a self-contained HTML showcase (specs/LABS.md, Tools and process): every lab in
// light and dark (and both stylesheets with --flavors), images embedded as WebP data URIs, each
// opening larger on click.
//
//   tools/build-web.sh
//   node tools/showcase.mjs --out <file.html> [--labs button,select] [--flavors] [--title <text>]
//                           [--note <text>] [--interact <script.mjs>]
//
// --interact names a module whose default export `async (page, lab, flavor) => void` runs before
// each screenshot, to open a menu or hover a button; `flavor` is 'reference' or 'shadcn'. Its
// points are those of a page without the lab's outline, which `--interact` hides, unless the
// module exports `outline = true`; its `height` export is the window's height when `--height`
// gives none. A lab whose picture the script's input does not change, or, among the labs of
// `--labs`, one it sends no input to, is named at the end, and the run fails, as it does when a
// page reports an error or `--labs` names no lab. Screenshots land in dist/shots/ too.

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { escapeHtml, flag, launch, openLab, option, root, serve, settled, toWebp } from './browser.mjs';

/** Every lab's id, in the order `labs/src/registry.rs` declares them. */
const allLabs = () =>
  Array.from(
    readFileSync(join(root, 'labs', 'src', 'registry.rs'), 'utf8').matchAll(/^ {4}\w+ "([\w-]+)" "/gm),
    ([, id]) => id,
  );
const labs = option('labs', '').split(',').filter(Boolean);
const chosen = labs.length > 0;
// The web labs open another lab for an id they do not know, without a word.
const known = allLabs();
const unknown = labs.filter((lab) => !known.includes(lab));
if (unknown.length) {
  console.error(`No such lab: ${unknown.join(', ')}`);
  process.exit(1);
}
if (!chosen) labs.push(...known);
const flavors = flag('flavors') ? ['reference', 'shadcn'] : ['reference'];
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
const height = Number(option('height', String(script?.height ?? 1300)));

const server = await serve();
const browser = await launch();
const shots = [];
const untouched = [];
const idle = [];
const failed = [];
const shotDir = join(root, 'dist', 'shots');
mkdirSync(shotDir, { recursive: true });
// One context for each look: its pages share the browser's copy of the bundle.
const contexts = new Map();
for (const lab of labs) {
  for (const flavor of flavors) {
    for (const theme of ['light', 'dark']) {
      const look = `${flavor} ${theme}`;
      if (!contexts.has(look)) {
        contexts.set(look, await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 1 }));
      }
      const page = await contexts.get(look).newPage();
      const errors = [];
      page.on('pageerror', (error) => errors.push(String(error)));
      page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
      const url = `${server.base}/index.html?lab=${lab}&theme=${theme}&flavor=${flavor}&outline=${outline}`;
      await openLab(page, url).catch((error) => errors.push(String(error)));
      const before = await settled(page);
      const input = countInput(page);
      await script?.default(page, lab, flavor);
      const png = script ? await settled(page) : before;
      if (script && input.count === 0) idle.push(`${lab} ${look}`);
      else if (script && before.equals(png)) untouched.push(`${lab} ${look}`);
      writeFileSync(join(shotDir, `${lab}-${flavor}-${theme}.png`), png);
      if (errors.length) {
        failed.push(`${lab} ${look}`);
        console.error(`${lab} ${look}:`, errors.join('\n'));
      }
      shots.push({ lab, flavor, theme, src: await toWebp(page, png, 0.8) });
      await page.close();
      console.log(`shot ${lab} ${look}`);
    }
  }
}
await browser.close();
server.close();

const rows = labs
  .map((lab) => {
    const cells = shots
      .filter((shot) => shot.lab === lab)
      .map(
        (shot) =>
          `<figure><img src="${shot.src}" alt="${escapeHtml(`${lab}, ${shot.flavor}, ${shot.theme}`)}" loading="lazy"><figcaption>${escapeHtml(`${shot.flavor} · ${shot.theme}`)}</figcaption></figure>`,
      )
      .join('');
    return `<section><h2>${escapeHtml(lab)}</h2><div class="grid">${cells}</div></section>`;
  })
  .join('\n');
writeFileSync(
  out,
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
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
<h1>${escapeHtml(title)}</h1>${note ? `<p class="note">${escapeHtml(note)}</p>` : ''}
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
if (idle.length) {
  // Over every lab a script passes by those it does not know; one named for it must be pressed.
  console.error(`${interactPath} sent no input to: ${idle.join(', ')}`);
  if (chosen) process.exitCode = 1;
}
if (failed.length) {
  console.error(`These pages reported errors: ${failed.join(', ')}`);
  process.exitCode = 1;
}
