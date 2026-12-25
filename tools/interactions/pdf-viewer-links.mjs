// Brings the PDF viewer lab's "Links, destinations and overlays" section to the top of a 1100 by
// 1000 viewport, then reveals the caller's note on page 2 with "Reveal the note".
export const height = 1000;

export default async function interact(page, lab) {
  if (lab !== 'pdf-viewer') return;
  await page.mouse.move(1060, 600);
  for (let step = 0; step < 13; step += 1) {
    await page.mouse.wheel(0, 100);
    await page.waitForTimeout(40);
  }
  await page.waitForTimeout(600);
  // shadcn/ui's taller sections above move the buttons down.
  const shift = page.url().includes('flavor=shadcn') ? 20 : 0;
  await page.mouse.click(257, 255 + shift);
  await page.waitForTimeout(1200);
}
