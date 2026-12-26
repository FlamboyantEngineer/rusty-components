// Turns the PDF viewer lab's report a quarter turn clockwise from its commands menu, in a 1100
// by 1000 viewport, then opens the menu again to show its entries.
export const height = 1000;

export default async function interact(page, lab) {
  if (lab !== 'pdf-viewer') return;
  // shadcn/ui's larger controls move the menu button right and down.
  const more = page.url().includes('flavor=shadcn') ? { x: 968, y: 274 } : { x: 932, y: 264 };
  await page.mouse.click(more.x, more.y);
  await page.waitForTimeout(400);
  await page.mouse.click(more.x - 120, more.y + 34);
  await page.waitForTimeout(1500);
  await page.mouse.click(more.x, more.y);
  await page.waitForTimeout(400);
}
