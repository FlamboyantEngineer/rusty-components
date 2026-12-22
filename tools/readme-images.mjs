#!/usr/bin/env node
// Makes the README pictures (docs/images/*.webp) from the web labs, at two device pixels per point.
//
//   tools/build-web.sh
//   node tools/readme-images.mjs [controls,fields]
//
// A picture is rows of columns of shots. A shot is one lab in one theme, cut to `clip`
// [x, y, width, height] in points. `click` presses a point first, to open an overlay.
// When a lab's layout changes, change its clip and look at the new picture.

import { createServer } from 'node:http';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(root, 'tools', 'package.json'));
const { chromium } = require('playwright');

/** The same rows of columns side by side, light then dark. */
const both = (...shots) =>
  [['light', 'dark'].map((theme) => shots.map((shot) => ({ ...shot, theme })))];

const pictures = {
  controls: both(
    { lab: 'button', clip: [274, 570, 530, 76] },
    { lab: 'dropdown-menu', clip: [274, 352, 530, 262], click: [312, 376] },
    { lab: 'tabs', clip: [274, 372, 530, 132] },
    { lab: 'choice-group', clip: [274, 220, 530, 256] },
  ),
  fields: [
    ['light', 'dark'].flatMap((theme) => [
      [{ lab: 'date-time-field', theme, clip: [281, 216, 238, 326], click: [388, 260] }],
      [{ lab: 'color-field', theme, clip: [281, 236, 219, 326], click: [324, 277] }],
    ]),
    ['light', 'dark'].map((theme) => [
      { lab: 'number-field', theme, clip: [274, 284, 471, 204] },
    ]),
  ],
  'data-views': [
    [[{ lab: 'table', theme: 'light', clip: [274, 236, 960, 282] }]],
    [[{ lab: 'board', theme: 'dark', clip: [30, 230, 960, 466] }]],
    [[{ lab: 'timeline', theme: 'light', clip: [274, 236, 960, 390] }]],
  ],
  charts: [
    [[{ lab: 'chart', theme: 'light', clip: [274, 258, 960, 320] }]],
    [[{ lab: 'linked-line-chart', theme: 'dark', clip: [274, 550, 960, 240] }]],
  ],
  editors: [
    [
      [{ lab: 'code-editor', theme: 'light', clip: [274, 586, 474, 250] }],
      [{ lab: 'text-diff', theme: 'dark', clip: [274, 262, 474, 250] }],
    ],
    [[{ lab: 'diagram-canvas', theme: 'dark', clip: [274, 250, 960, 500] }]],
  ],
  conversation: [
    [
      [{ lab: 'chat', theme: 'light', clip: [756, 290, 480, 556] }],
      [
        { lab: 'chat-tool-call', theme: 'dark', clip: [274, 272, 576, 270] },
        { lab: 'comment-thread', theme: 'dark', clip: [274, 212, 576, 272], scroll: -4000 },
      ],
    ],
  ],
};

const wanted = process.argv[2]?.split(',') ?? Object.keys(pictures);
const web = join(root, 'dist', 'web');
const out = join(root, 'docs', 'images');
mkdirSync(out, { recursive: true });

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
const browser = await chromium.launch({
  args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'],
});

async function shoot({ lab, theme, clip: [x, y, width, height], click, scroll }) {
  // An emulated scale factor does not reach the canvas's device pixel size, so the window is twice
  // as large and the page reads a ratio of 2. The labs still take the pointer in points.
  const page = await browser.newPage({ viewport: { width: 2800, height: 2000 } });
  await page.addInitScript(() => {
    Object.defineProperty(window, 'devicePixelRatio', { get: () => 2 });
  });
  page.on('pageerror', (error) => {
    throw new Error(`${lab} ${theme}: ${error}`);
  });
  await page.goto(`${base}index.html?lab=${lab}&theme=${theme}`);
  await page.waitForTimeout(4000);
  if (scroll) {
    await page.mouse.move(700, 600);
    await page.mouse.wheel(0, scroll);
    await page.waitForTimeout(1500);
  }
  if (click) {
    await page.mouse.click(...click);
    await page.waitForTimeout(1500);
  }
  // Park the pointer on the header, away from hover styles and tooltips.
  await page.mouse.move(620, 8);
  await page.waitForTimeout(1500);
  const png = await page.screenshot({
    clip: { x: x * 2, y: y * 2, width: width * 2, height: height * 2 },
  });
  await page.close();
  return `<img width="${width}" height="${height}" src="data:image/png;base64,${png.toString('base64')}">`;
}

for (const name of wanted) {
  let body = '';
  for (const row of pictures[name]) {
    body += '<div class="row">';
    for (const column of row) {
      body += '<div class="column">';
      for (const shot of column) body += await shoot(shot);
      body += '</div>';
    }
    body += '</div>';
  }
  const page = await browser.newPage({
    viewport: { width: 1600, height: 1000 },
    deviceScaleFactor: 2,
  });
  await page.setContent(`<style>
    body { margin: 0; background: transparent; }
    main { display: inline-flex; flex-direction: column; gap: 12px; }
    .row { display: flex; gap: 12px; }
    .column { display: flex; flex-direction: column; gap: 12px; }
    img { display: block; box-sizing: content-box; border: 1px solid #8886; border-radius: 8px; }
  </style><main>${body}</main>`);
  const png = await page.locator('main').screenshot({ omitBackground: true });
  // WebP through the browser's own encoder.
  const webp = await page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.width;
    canvas.height = image.height;
    canvas.getContext('2d').drawImage(image, 0, 0);
    return canvas.toDataURL('image/webp', 0.86);
  }, png.toString('base64'));
  const bytes = Buffer.from(webp.split(',')[1], 'base64');
  writeFileSync(join(out, `${name}.webp`), bytes);
  await page.close();
  console.log(`${name}.webp ${Math.round(bytes.length / 1024)} KB`);
}
await browser.close();
server.close();
