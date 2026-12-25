// Interactions for the image hotspots showcase in a 1100 by 1000 viewport: focus the first
// viewport with a click on its empty side and zoom in twice with the `=` key, so the shot shows a
// zoomed, scrolled canvas with its hotspots still on their parts of the picture.
export const height = 1000;

export default async function interact(page, lab) {
  if (lab !== 'image-hotspots') return;
  await page.mouse.click(150, 320);
  for (const _ of [1, 2, 3]) {
    await page.keyboard.press('Equal');
    await page.waitForTimeout(150);
  }
  await page.mouse.move(700, 560);
  await page.waitForTimeout(300);
}
