// What the tools that open the web labs share: command-line options, Playwright, a static server
// and a wait for a still picture.

import { createReadStream, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { dirname, extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

/** The repository's root. */
export const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');

const args = process.argv.slice(2);

/** The value after `--name`, or `fallback`. */
export function option(name, fallback) {
  const index = args.indexOf(`--${name}`);
  return index >= 0 && index + 1 < args.length ? args[index + 1] : fallback;
}

/** Whether `--name` is given. */
export const flag = (name) => args.includes(`--${name}`);

/** Playwright's Chromium: the package in tools/ or the caller's folder, else the global install. */
export function loadChromium() {
  const global = join(dirname(process.execPath), '..', 'lib', 'node_modules', sep);
  for (const base of [join(root, 'tools', sep), join(process.cwd(), sep), global]) {
    try {
      return createRequire(base)('playwright').chromium;
    } catch (error) {
      if (error.code !== 'MODULE_NOT_FOUND') throw error;
    }
  }
  throw new Error('Playwright is missing: run `npm install` in tools/.');
}

/** A browser that draws WebGL in software, so that every machine gives the same picture. */
export const launch = () =>
  loadChromium().launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });

const types = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.mjs': 'text/javascript',
  '.css': 'text/css',
  '.wasm': 'application/wasm',
  '.woff2': 'font/woff2',
  '.svg': 'image/svg+xml',
};

/** Serves each folder of `mounts` under its prefix (dist/web under / by default) on a free port:
 * `{ base, close }`, `base` without a slash at its end. */
export async function serve(mounts = { '/': join(root, 'dist', 'web') }) {
  const server = createServer((request, response) => {
    const path = decodeURIComponent(new URL(request.url ?? '/', 'http://x').pathname);
    const prefix = Object.keys(mounts).find((start) => path.startsWith(start));
    const folder = prefix && resolve(mounts[prefix]);
    const file = folder && normalize(join(folder, path.slice(prefix.length) || 'index.html'));
    if (!file?.startsWith(folder + sep) || !statSync(file, { throwIfNoEntry: false })?.isFile()) {
      response.writeHead(404).end();
      return;
    }
    // The port is new in each run, so what the browser keeps never outlives the build.
    response.writeHead(200, {
      'content-type': types[extname(file)] ?? 'application/octet-stream',
      'cache-control': 'max-age=86400',
    });
    createReadStream(file).pipe(response);
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  return { base: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}

/** Opens a lab page and waits until egui has sized the canvas for its first frame. */
export async function openLab(page, url) {
  await page.goto(url);
  await page.waitForFunction(() => document.getElementById('lab-canvas').width !== 300);
}

/** Screenshots until two pictures in a row match: egui paints a few frames after loading. */
export async function settled(page) {
  let previous = await page.screenshot();
  for (let attempt = 0; attempt < 20; attempt += 1) {
    await page.waitForTimeout(150);
    const next = await page.screenshot();
    if (next.equals(previous)) return next;
    previous = next;
  }
  return previous;
}

/** A PNG as a WebP data URI, by the browser's own encoder. */
export const toWebp = (page, png, quality) =>
  page.evaluate(
    async ([data, quality]) => {
      const image = new Image();
      image.src = `data:image/png;base64,${data}`;
      await image.decode();
      const canvas = document.createElement('canvas');
      canvas.width = image.width;
      canvas.height = image.height;
      canvas.getContext('2d').drawImage(image, 0, 0);
      return canvas.toDataURL('image/webp', quality);
    },
    [png.toString('base64'), quality],
  );

const entities = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' };

/** `text` for an HTML text or attribute. */
export const escapeHtml = (text) => String(text).replace(/[&<>"]/g, (c) => entities[c]);
