// Before the data view labs' screenshots: opens a crowded day's `+n more` list in the calendar
// view, holds a card mid-drag over another column of the board, and holds the dashboard grid's
// Notes tile mid-move onto the first row, pushing the tiles there down, and opens a relation
// matrix cell's menu, and opens the table's Color filter and ticks Red, at the positions the labs
// draw them in a 1100 px wide viewport (the shadcn flavor's rows sit lower).
const positions = {
  reference: {
    'calendar-view': { click: [476, 541] },
    board: { drag: [[170, 600], [445, 428]] },
    'dashboard-grid': { drag: [[673, 674], [300, 300]] },
    'relation-matrix': { context: [441, 390] },
    table: { clicks: [[331, 4199], [342, 4412]] },
  },
  shadcn: {
    'calendar-view': { click: [478, 556] },
    board: { drag: [[180, 620], [445, 440]] },
    'dashboard-grid': { drag: [[673, 703], [300, 329]] },
    'relation-matrix': { context: [441, 413] },
    table: { clicks: [[336, 4244], [345, 4483]] },
  },
};

export default async function interact(page, lab) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const step = positions[flavor][lab];
  if (!step) return;
  if (step.click) await page.mouse.click(...step.click);
  for (const point of step.clicks ?? []) {
    await page.mouse.click(...point);
    await page.waitForTimeout(300);
  }
  if (step.context) {
    await page.mouse.move(...step.context);
    await page.waitForTimeout(100);
    await page.mouse.click(...step.context, { button: 'right' });
  }
  if (step.drag) {
    // Held, not dropped, so the shot shows the faded card and where it would land.
    const [from, to] = step.drag;
    await page.mouse.move(...from);
    await page.mouse.down();
    for (let part = 1; part <= 10; part += 1) {
      await page.mouse.move(
        from[0] + ((to[0] - from[0]) * part) / 10,
        from[1] + ((to[1] - from[1]) * part) / 10,
      );
      await page.waitForTimeout(16);
    }
  }
  await page.waitForTimeout(500);
}
