// Writes the pixel parity report: one self-contained HTML page (pictures as data URIs), the
// cases that differ first, each with the ui-components picture, the rusty-components picture,
// the changed pixels in red and the layout differences in words.

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const escape = (text) =>
  String(text).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

const image = (out, name) =>
  `data:image/png;base64,${readFileSync(join(out, 'shots', name)).toString('base64')}`;

export function writeReport(out, { commit, tolerance, boxTolerance, sizeTolerance, results }) {
  const sorted = [...results].sort(
    (a, b) => Number(a.pass) - Number(b.pass) || b.diffPercent - a.diffPercent,
  );
  const passed = results.filter((result) => result.pass).length;
  const rows = sorted
    .map((result) => {
      const name = `${result.case}-${result.flavor}-${result.theme}`;
      const notes = result.layout.length
        ? `<ul>${result.layout.map((text) => `<li>${escape(text)}</li>`).join('')}</ul>`
        : '<p class="quiet">Boxes, gaps and margins match.</p>';
      return `<section class="${result.pass ? 'pass' : 'fail'}">
  <h2>${escape(result.case)} <small>${escape(result.flavor)} · ${escape(result.theme)}</small>
    <span class="tag">${result.pass ? 'match' : 'differs'}</span>
    <span class="pct">${result.diffPercent.toFixed(2)}% pixels</span></h2>
  <div class="shots">
    <figure><figcaption>ui-components</figcaption><img src="${image(out, `${name}-ui.png`)}" alt="" /></figure>
    <figure><figcaption>rusty-components</figcaption><img src="${image(out, `${name}-rusty.png`)}" alt="" /></figure>
    <figure><figcaption>changed pixels</figcaption><img src="${image(out, `${name}-diff.png`)}" alt="" /></figure>
  </div>
  ${notes}
</section>`;
    })
    .join('\n');
  const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8" /><title>Pixel parity</title>
<style>
body { font: 14px/1.5 system-ui, sans-serif; margin: 24px; color: #1f2328; background: #f6f8fa; }
h1 { font-size: 22px; margin: 0 0 4px; }
section { background: #fff; border: 1px solid #d1d9e0; border-radius: 8px; padding: 12px 16px; margin: 12px 0; }
section.fail { border-left: 4px solid #cf222e; }
section.pass { border-left: 4px solid #1a7f37; }
h2 { font-size: 15px; margin: 0 0 8px; display: flex; gap: 10px; align-items: baseline; }
h2 small { color: #59636e; font-weight: 400; }
.tag { font-size: 12px; padding: 0 6px; border-radius: 10px; background: #eff2f5; }
.fail .tag { background: #ffebe9; color: #a40e26; }
.pct { margin-left: auto; font-variant-numeric: tabular-nums; color: #59636e; }
.shots { display: flex; gap: 12px; flex-wrap: wrap; }
figure { margin: 0; }
figcaption { font-size: 12px; color: #59636e; }
img { display: block; border: 1px solid #d1d9e0; image-rendering: pixelated; max-width: 100%; }
ul { margin: 8px 0 0; padding-left: 20px; }
.quiet { color: #59636e; margin: 8px 0 0; }
</style></head><body>
<h1>Pixel parity: ui-components vs rusty-components</h1>
<p>${passed} of ${results.length} cases match. ui-components ${escape(commit.slice(0, 10))}.
A case matches when at most ${tolerance}% of the pixels in its content box differ and every
margin, gap and position is within ${boxTolerance} px and every size within ${boxTolerance} px or
${sizeTolerance}%, whichever is more (the browser and egui draw the same type a few percent apart).</p>
${rows}
</body></html>`;
  writeFileSync(join(out, 'index.html'), html);
}
