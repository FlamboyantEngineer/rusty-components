// Jumps the Chat parts lab to its "References in running text" section through the outline.
// Its points count the outline at the page's left.
export const outline = true;

export default async function interact(page) {
  for (let step = 0; step < 40; step += 1) {
    await page.mouse.move(600, 500);
    await page.mouse.wheel(0, 2000);
    await page.waitForTimeout(30);
  }
  await page.waitForTimeout(500);
  await page.mouse.click(96, 147);
  await page.waitForTimeout(1200);
  await page.mouse.move(1090, 890);
}
