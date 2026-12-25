// Before the data view labs' screenshots: opens a crowded day's `+n more` list in the calendar
// view, holds a card mid-drag over another column of the board, and holds the dashboard grid's
// Notes tile mid-move onto the first row, pushing the tiles there down, and opens a relation
// matrix cell's menu, scrolls the loading table to its end, then edits a table weight and exports
// the edited table as CSV, reveals a far row between a table's pinned rows, sorts the pivot table by its 2026 column
// descending, at the positions the labs draw them in a 1100 px wide viewport
// (the shadcn flavor's rows sit lower).
const positions = {
  reference: {
    'calendar-view': { click: [476, 541] },
    board: { drag: [[170, 600], [445, 428]] },
    'dashboard-grid': { drag: [[673, 674], [300, 300]] },
    'relation-matrix': { context: [441, 390] },
    table: { wheel: [500, 6234], edit: [950, 5264], text: '150', then: [188, 5143] },
    'table-rows': { click: [98, 1181] },
    'pivot-table': { clicks: [[708, 493], [708, 493]] },
  },
  shadcn: {
    'calendar-view': { click: [478, 556] },
    board: { drag: [[180, 620], [445, 440]] },
    'dashboard-grid': { drag: [[673, 703], [300, 329]] },
    'relation-matrix': { context: [441, 413] },
    table: { wheel: [500, 6336], edit: [950, 5339], text: '150', then: [193, 5216] },
    'table-rows': { click: [100, 1193] },
    'pivot-table': { clicks: [[708, 518], [708, 518]] },
  },
};

export const height = 6500;

export default async function interact(page, lab) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const step = positions[flavor][lab];
  if (!step) return;
  if (step.click) await page.mouse.click(...step.click);
  for (const point of step.clicks ?? []) {
    await page.mouse.click(...point);
    await page.waitForTimeout(300);
  }
  if (step.wheel) {
    // Scrolls a table to its end, so it asks for more rows and shows its loader.
    await page.mouse.move(...step.wheel);
    await page.mouse.wheel(0, 600);
    await page.waitForTimeout(300);
    // Again, to bring the loader the end grew by into view.
    await page.mouse.wheel(0, 200);
    await page.waitForTimeout(200);
  }
  if (step.edit) {
    // A double click opens the cell's editor; Enter commits the typed text.
    await page.mouse.dblclick(...step.edit);
    await page.waitForTimeout(300);
    await page.keyboard.press('Control+A');
    await page.keyboard.type(step.text);
    await page.keyboard.press('Enter');
    await page.waitForTimeout(300);
  }
  if (step.then) {
    await page.mouse.click(...step.then);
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
