// Interactions for the media viewer showcase: the viewer opens on the first picture with its stage
// focused; zoom in twice with the `=` key so the shot shows a zoomed picture in its viewport.
export default async function interact(page, lab) {
  if (lab !== 'media-viewer') return;
  for (const _ of [1, 2]) {
    await page.keyboard.press('Equal');
    await page.waitForTimeout(150);
  }
  await page.waitForTimeout(300);
}
