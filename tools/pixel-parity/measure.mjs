// Compares two screenshots of one case in a browser page (canvas pixel buffers, no packages):
// the share of pixels that differ, and the layout of each picture: the content box, the rows of
// content (runs of rows with drawing, split by blank rows), the items in each row (runs of
// columns, split by blank columns) and the gaps and margins between them.

/** Blank columns that split two items in a row: fewer are a space between words. */
const ITEM_GAP = 6;
/** Blank rows that split two rows of content. */
const ROW_GAP = 3;
/** A channel differing by more than this counts as drawn (against the background) or changed. */
const INK = 24;
const CHANGED = 48;
/** How far, in pixels, a pixel may move before it counts as changed. */
const SHIFT = 1;

function analyse(pngs, options) {
  const decode = (base64) =>
    new Promise((done, fail) => {
      const image = new Image();
      image.onload = () => {
        const canvas = document.createElement('canvas');
        canvas.width = image.width;
        canvas.height = image.height;
        const context = canvas.getContext('2d', { willReadFrequently: true });
        context.drawImage(image, 0, 0);
        done(context.getImageData(0, 0, image.width, image.height));
      };
      image.onerror = fail;
      image.src = `data:image/png;base64,${base64}`;
    });

  const layoutOf = (data, rect) => {
    const { width, data: px } = data;
    const bg = [px[4 * (width + 1)], px[4 * (width + 1) + 1], px[4 * (width + 1) + 2]];
    const inked = (x, y) => {
      const i = 4 * (y * width + x);
      return (
        Math.abs(px[i] - bg[0]) > options.ink ||
        Math.abs(px[i + 1] - bg[1]) > options.ink ||
        Math.abs(px[i + 2] - bg[2]) > options.ink
      );
    };
    const runs = (from, to, has, gap) => {
      const found = [];
      let start = -1;
      let last = -1;
      for (let at = from; at < to; at += 1) {
        if (!has(at)) continue;
        if (start >= 0 && at - last - 1 >= gap) {
          found.push([start, last + 1]);
          start = at;
        } else if (start < 0) start = at;
        last = at;
      }
      if (start >= 0) found.push([start, last + 1]);
      return found;
    };
    const rows = runs(rect.y, rect.y + rect.h, (y) => {
      for (let x = rect.x; x < rect.x + rect.w; x += 1) if (inked(x, y)) return true;
      return false;
    }, options.rowGap).map(([top, bottom]) => {
      const items = runs(rect.x, rect.x + rect.w, (x) => {
        for (let y = top; y < bottom; y += 1) if (inked(x, y)) return true;
        return false;
      }, options.itemGap).map(([left, right]) => {
        // Each item's own vertical extent inside the row.
        let itemTop = bottom;
        let itemBottom = top;
        for (let y = top; y < bottom; y += 1) {
          for (let x = left; x < right; x += 1) {
            if (inked(x, y)) {
              itemTop = Math.min(itemTop, y);
              itemBottom = Math.max(itemBottom, y + 1);
              break;
            }
          }
        }
        return { x: left, y: itemTop, w: right - left, h: itemBottom - itemTop };
      });
      return { y: top, h: bottom - top, items };
    });
    if (rows.length === 0) return { box: null, rows };
    const left = Math.min(...rows.flatMap((row) => row.items.map((item) => item.x)));
    const right = Math.max(...rows.flatMap((row) => row.items.map((item) => item.x + item.w)));
    const box = { x: left, y: rows[0].y, w: right - left, h: rows.at(-1).y + rows.at(-1).h - rows[0].y };
    return { box, rows, background: bg };
  };

  const nearest = (from, x, y, to, width, height) => {
    const i = 4 * (y * from.width + x);
    let best = 255;
    for (let dy = -options.shift; dy <= options.shift; dy += 1) {
      for (let dx = -options.shift; dx <= options.shift; dx += 1) {
        const tx = x + dx;
        const ty = y + dy;
        if (tx < 0 || ty < 0 || tx >= width || ty >= height) continue;
        const j = 4 * (ty * to.width + tx);
        const delta = Math.max(
          Math.abs(from.data[i] - to.data[j]),
          Math.abs(from.data[i + 1] - to.data[j + 1]),
          Math.abs(from.data[i + 2] - to.data[j + 2]),
        );
        if (delta < best) best = delta;
        if (best <= options.changed) return best;
      }
    }
    return best;
  };

  return Promise.all(pngs.map(decode)).then(([ui, rusty]) => {
    const width = Math.min(ui.width, rusty.width);
    const height = Math.min(ui.height, rusty.height);
    const whole = { x: 2, y: 2, w: width - 4, h: height - 4 };
    const a = layoutOf(ui, whole);
    const b = layoutOf(rusty, whole);
    // Pixels that differ, counted inside the union of both content boxes.
    const union = a.box && b.box
      ? {
          x: Math.min(a.box.x, b.box.x),
          y: Math.min(a.box.y, b.box.y),
          w: Math.max(a.box.x + a.box.w, b.box.x + b.box.w) - Math.min(a.box.x, b.box.x),
          h: Math.max(a.box.y + a.box.h, b.box.y + b.box.h) - Math.min(a.box.y, b.box.y),
        }
      : whole;
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d');
    const diff = context.createImageData(width, height);
    let changed = 0;
    for (let y = 0; y < height; y += 1) {
      for (let x = 0; x < width; x += 1) {
        const i = 4 * (y * ui.width + x);
        const k = 4 * (y * width + x);
        // A pixel differs when no pixel of the other picture within `options.shift` matches it,
        // both ways: anti-aliasing and sub-pixel glyph placement move edges by a pixel.
        const delta = Math.max(
          nearest(ui, x, y, rusty, width, height),
          nearest(rusty, x, y, ui, width, height),
        );
        const gray = (ui.data[i] + ui.data[i + 1] + ui.data[i + 2]) / 3;
        const faded = 200 + gray * (55 / 255);
        const inside =
          x >= union.x && x < union.x + union.w && y >= union.y && y < union.y + union.h;
        if (delta > options.changed) {
          if (inside) changed += 1;
          diff.data.set([230, 30, 60, 255], k);
        } else diff.data.set([faded, faded, faded, 255], k);
      }
    }
    context.putImageData(diff, 0, 0);
    return {
      ui: a,
      rusty: b,
      changed,
      area: union.w * union.h,
      diffPng: canvas.toDataURL('image/png').split(',')[1],
    };
  });
}

const fmt = (value) => (value > 0 ? `+${value}` : `${value}`);

/** Plain-language layout differences, worst first, and the largest box delta in pixels. */
export function compareLayouts(ui, rusty, boxTolerance, sizeTolerance = 0) {
  const notes = [];
  let worst = 0;
  // A place (margin, gap, top) may differ by `boxTolerance` pixels; a size by that or
  // `sizeTolerance` percent of it, whichever is more, since the browser and egui draw the same
  // type a few percent apart.
  const note = (delta, text, base = 0) => {
    worst = Math.max(worst, Math.abs(delta));
    const allowed = Math.max(boxTolerance, (Math.abs(base) * sizeTolerance) / 100);
    if (Math.abs(delta) > allowed) notes.push({ size: Math.abs(delta), text });
  };
  if (!ui.box || !rusty.box) {
    return { notes: [ui.box ? 'rusty drew nothing' : 'ui-components drew nothing'], worst: 99, structure: false };
  }
  note(rusty.box.x - ui.box.x, `left margin ${ui.box.x}→${rusty.box.x}`);
  note(rusty.box.y - ui.box.y, `top margin ${ui.box.y}→${rusty.box.y}`);
  note(rusty.box.w - ui.box.w, `content width ${ui.box.w}→${rusty.box.w}`, ui.box.w);
  note(rusty.box.h - ui.box.h, `content height ${ui.box.h}→${rusty.box.h}`, ui.box.h);
  let structure = ui.rows.length === rusty.rows.length;
  if (!structure) {
    notes.unshift({ size: 100, text: `rows ${ui.rows.length}→${rusty.rows.length}` });
  }
  const rowCount = Math.min(ui.rows.length, rusty.rows.length);
  for (let r = 0; r < rowCount; r += 1) {
    const [a, b] = [ui.rows[r], rusty.rows[r]];
    const tag = `row ${r + 1}`;
    note(b.h - a.h, `${tag} height ${a.h}→${b.h}`, a.h);
    if (r > 0) {
      const gapA = a.y - (ui.rows[r - 1].y + ui.rows[r - 1].h);
      const gapB = b.y - (rusty.rows[r - 1].y + rusty.rows[r - 1].h);
      note(gapB - gapA, `gap above ${tag} ${gapA}→${gapB}`);
    }
    if (a.items.length !== b.items.length) {
      structure = false;
      notes.push({ size: 50, text: `${tag} items ${a.items.length}→${b.items.length}` });
      continue;
    }
    a.items.forEach((itemA, index) => {
      const itemB = b.items[index];
      const name = `${tag} item ${index + 1}`;
      note(itemB.w - itemA.w, `${name} width ${itemA.w}→${itemB.w}`, itemA.w);
      note(itemB.h - itemA.h, `${name} height ${itemA.h}→${itemB.h}`, itemA.h);
      note(itemB.y - itemA.y, `${name} top ${itemA.y}→${itemB.y}`);
      if (index > 0) {
        const prevA = a.items[index - 1];
        const prevB = b.items[index - 1];
        const gapA = itemA.x - (prevA.x + prevA.w);
        const gapB = itemB.x - (prevB.x + prevB.w);
        note(gapB - gapA, `${name} gap before ${gapA}→${gapB}`);
      }
    });
  }
  notes.sort((left, right) => right.size - left.size);
  return { notes: notes.map((entry) => entry.text), worst, structure };
}

/** Measures one case: `page` is any open page, used only for its canvas. */
export async function measure(page, uiPng, rustyPng, { tolerance, boxTolerance, sizeTolerance }) {
  const options = { ink: INK, changed: CHANGED, itemGap: ITEM_GAP, rowGap: ROW_GAP, shift: SHIFT };
  const raw = await page.evaluate(
    ([source, pngs, settings]) => {
      // eslint-disable-next-line no-new-func -- the analysis runs in the page, sent as text.
      const analyseInPage = new Function(`return (${source})`)();
      return analyseInPage(pngs, settings);
    },
    [analyse.toString(), [uiPng.toString('base64'), rustyPng.toString('base64')], options],
  );
  const diffPercent = raw.area > 0 ? (100 * raw.changed) / raw.area : 0;
  const layout = compareLayouts(raw.ui, raw.rusty, boxTolerance, sizeTolerance);
  return {
    diffPercent,
    layout: layout.notes,
    worstBoxDelta: layout.worst,
    sameStructure: layout.structure,
    pass: diffPercent <= tolerance && layout.notes.length === 0,
    ui: raw.ui,
    rusty: raw.rusty,
    diffPng: Buffer.from(raw.diffPng, 'base64'),
  };
}
