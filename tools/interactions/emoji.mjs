// Searches the emoji picker lab's first picker and moves into its results, then opens the
// picker of the "From a button" sample and searches it, before the screenshot. Positions are
// those the web lab draws in a 1100 px wide viewport.
const search = [200, 329];
const button = [89, 830];

export default async function interact(page, lab) {
  if (lab !== 'emoji-picker') return;
  await page.mouse.click(...search);
  await page.keyboard.type('heart');
  await page.waitForTimeout(300);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(300);
  await page.mouse.click(...button);
  await page.waitForTimeout(500);
  await page.keyboard.type('cat');
  await page.waitForTimeout(600);
}
