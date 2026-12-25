// Puts the PDF viewer lab's report in its reading states before the screenshot, in a 1100 by
// 1400 viewport: "harvest" found from the toolbar's find row, stepped to its second match, and
// the first line of the report selected by a drag over its text.
export const height = 1400;

export default async function interact(page, lab) {
  if (lab !== 'pdf-viewer') return;
  // shadcn/ui's taller controls move the toolbar and the page down.
  const shift = page.url().includes("flavor=shadcn") ? 10 : 0;
  await page.mouse.click(660, 247 + shift);
  await page.waitForTimeout(150);
  await page.keyboard.type('harvest');
  await page.waitForTimeout(400);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(400);
  await page.mouse.move(162, 521 + shift);
  await page.mouse.down();
  for (const x of [250, 400, 550, 692]) {
    await page.mouse.move(x, 521 + shift);
    await page.waitForTimeout(60);
  }
  await page.mouse.up();
  await page.waitForTimeout(400);
}
