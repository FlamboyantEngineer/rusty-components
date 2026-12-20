// The lab picker in the bar: opens it before the button lab's shot and scrolls its list with
// the mouse wheel. Type directly after opening to exercise the search box's initial focus.
const trigger = { x: 300, y: 34 };

export default async function interact(page, lab) {
  await page.mouse.click(trigger.x, trigger.y);
  await page.waitForTimeout(300);
  if (lab === 'event-chart' || lab === 'select-field') {
    await page.keyboard.type(lab === 'event-chart' ? 'chart' : 'glyph', { delay: 40 });
    return;
  }
  await page.mouse.move(trigger.x, trigger.y + 200);
  for (let step = 0; step < 6; step += 1) {
    await page.mouse.wheel(0, 120);
    await page.waitForTimeout(60);
  }
  await page.waitForTimeout(400);
}
