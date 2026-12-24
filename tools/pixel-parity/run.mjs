#!/usr/bin/env node
// Pixel parity: draws the same layouts with ui-components (in Chromium) and rusty-components
// (the web labs, `?parity=<case>`), then compares the two pictures pixel by pixel and box by box:
// how many pixels differ, where each component sits, how big it is and the gaps and margins
// between components. Optional: nothing runs it automatically, and nothing installs
// ui-components until it runs.
//
//   node tools/pixel-parity/run.mjs [--cases a,b] [--themes light,dark]
//     [--flavors reference,shadcn] [--tolerance 3] [--box-tolerance 1] [--size-tolerance 4]
//     [--ui-components <checkout>] [--ref dev] [--skip-web-build] [--out <dir>] [--fail]
//
// Without --ui-components it clones ui-components (shallow, --ref, default dev) into the OS
// temporary directory and runs `npm ci` there on the first run, reusing both afterwards. The
// report (index.html, report.json and the PNGs) goes to <tmp>/rusty-pixel-parity/report unless
// --out says otherwise. Exits 0 unless --fail is given and a case differs beyond the tolerances.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { flag, launch, option, root, serve, settled } from '../browser.mjs';
import { measure } from './measure.mjs';
import { writeReport } from './report.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const list = (name, fallback) => option(name, fallback).split(',').filter(Boolean);

const work = join(tmpdir(), 'rusty-pixel-parity');
const out = resolve(option('out', join(work, 'report')));
const tolerance = Number(option('tolerance', '3'));
const boxTolerance = Number(option('box-tolerance', '1'));
const sizeTolerance = Number(option('size-tolerance', '4'));
const themes = list('themes', 'light,dark');
const flavors = list('flavors', 'reference');
const allCases = JSON.parse(readFileSync(join(here, 'cases.json'), 'utf8'));
const wanted = option('cases', '');
const cases = wanted
  ? allCases.filter((entry) => wanted.split(',').includes(entry.id))
  : allCases;

const run = (command, commandArgs, cwd) =>
  execFileSync(command, commandArgs, { cwd, stdio: 'inherit' });

/** The ui-components checkout: the one given, or a shallow clone kept in the temporary directory. */
function uiCheckout() {
  const given = option('ui-components', '');
  if (given) return resolve(given);
  const checkout = join(work, 'ui-components');
  const ref = option('ref', 'dev');
  if (!existsSync(join(checkout, '.git'))) {
    mkdirSync(work, { recursive: true });
    console.log(`Cloning ui-components (${ref}) into ${checkout}`);
    run('git', [
      'clone',
      '--depth',
      '1',
      '--branch',
      ref,
      'https://github.com/FlamboyantEngineer/ui-components.git',
      checkout,
    ]);
  } else if (!flag('no-update')) {
    run('git', ['fetch', '--depth', '1', 'origin', ref], checkout);
    run('git', ['checkout', '--quiet', '--detach', 'FETCH_HEAD'], checkout);
  }
  return checkout;
}

/** Installs the checkout's packages when its lock file changed since the last install. */
function install(checkout) {
  const lock = join(checkout, 'package-lock.json');
  const stamp = join(checkout, 'node_modules', '.pixel-parity-lock');
  const current = readFileSync(lock, 'utf8');
  if (existsSync(stamp) && readFileSync(stamp, 'utf8') === current) return;
  console.log('Installing ui-components packages (npm ci)');
  run('npm', ['ci', '--no-audit', '--no-fund', '--ignore-scripts'], checkout);
  writeFileSync(stamp, current);
}

/** Builds the stylesheets, fonts and the case bundle into <work>/ui. */
async function buildUi(checkout) {
  const uiOut = join(work, 'ui');
  run('node', ['scripts/build-labs.mjs', '--reference', '--outdir', uiOut], checkout);
  const require = createRequire(join(checkout, 'package.json'));
  const esbuild = require('esbuild');
  await esbuild.build({
    entryPoints: [join(here, 'ui', 'cases.tsx')],
    outfile: join(uiOut, 'cases.js'),
    bundle: true,
    format: 'esm',
    platform: 'browser',
    jsx: 'automatic',
    minify: true,
    alias: { '@ui': join(checkout, 'src', 'index.ts') },
    nodePaths: [join(checkout, 'node_modules')],
    define: { 'process.env.NODE_ENV': '"production"' },
    loader: { '.pdf': 'file', '.mjs': 'js' },
    logLevel: 'warning',
  });
  writeFileSync(join(uiOut, 'page.html'), readFileSync(join(here, 'ui', 'page.html')));
  const commit = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: checkout, encoding: 'utf8' });
  return { uiOut, commit: commit.trim() };
}

async function main() {
  const checkout = uiCheckout();
  install(checkout);
  const { uiOut, commit } = await buildUi(checkout);
  if (!flag('skip-web-build')) run(join(root, 'tools', 'build-web.sh'), [], root);
  const rustyOut = join(root, 'dist', 'web');
  const server = await serve({ '/ui/': uiOut, '/rusty/': rustyOut });
  const { base } = server;
  const browser = await launch();
  const results = [];
  mkdirSync(join(out, 'shots'), { recursive: true });
  try {
    const context = await browser.newContext({ deviceScaleFactor: 1, reducedMotion: 'reduce' });
    const measurer = await context.newPage();
    for (const flavor of flavors) {
      for (const theme of themes) {
        for (const entry of cases) {
          const viewport = { width: entry.width, height: entry.height };
          const query = `case=${entry.id}&parity=${entry.id}&theme=${theme}&flavor=${flavor}`;
          const ui = await context.newPage();
          await ui.setViewportSize(viewport);
          await ui.goto(`${base}/ui/page.html?${query}`);
          await ui.waitForSelector('html[data-case-ready]');
          const uiShot = await settled(ui);
          await ui.close();
          const rusty = await context.newPage();
          await rusty.setViewportSize(viewport);
          await rusty.goto(`${base}/rusty/index.html?${query}`);
          await rusty.waitForTimeout(800);
          const rustyShot = await settled(rusty);
          await rusty.close();
          const name = `${entry.id}-${flavor}-${theme}`;
          writeFileSync(join(out, 'shots', `${name}-ui.png`), uiShot);
          writeFileSync(join(out, 'shots', `${name}-rusty.png`), rustyShot);
          const result = await measure(measurer, uiShot, rustyShot, { tolerance, boxTolerance, sizeTolerance });
          writeFileSync(join(out, 'shots', `${name}-diff.png`), result.diffPng);
          delete result.diffPng;
          results.push({ case: entry.id, flavor, theme, ...result });
          console.log(
            `${result.pass ? 'ok  ' : 'DIFF'} ${name}: ${result.diffPercent.toFixed(2)}% pixels` +
              (result.layout.length ? `; ${result.layout.slice(0, 3).join('; ')}` : ''),
          );
        }
      }
    }
  } finally {
    await browser.close();
    server.close();
  }
  writeFileSync(join(out, 'report.json'), JSON.stringify({ commit, tolerance, boxTolerance, sizeTolerance, results }, null, 2));
  writeReport(out, { commit, tolerance, boxTolerance, sizeTolerance, results });
  const failed = results.filter((result) => !result.pass);
  console.log(`\n${results.length - failed.length} of ${results.length} match. Report: ${join(out, 'index.html')}`);
  if (flag('fail') && failed.length > 0) process.exitCode = 1;
}

await main();
