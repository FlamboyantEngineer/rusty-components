// Opens the dock panel lab's drawer before its screenshot: a press on the narrow frame's
// Comments launcher, where the lab draws it in a 1100 by 1750 viewport.
export const height = 1750;

export default async function interact(page, lab) {
  if (lab === 'dock-panel') {
    await page.mouse.click(540, 1430);
    await page.waitForTimeout(300);
  }
}
