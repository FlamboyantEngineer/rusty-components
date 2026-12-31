// Rests the pointer on the "Follow the system theme" row of the git graph lab's first sample,
// in a 1100 px wide viewport without the outline, so its card opens before the screenshot.
export default async function interact(page, lab) {
  if (lab !== 'git-graph') return;
  await page.mouse.move(700, 541);
  await page.mouse.move(700, 545);
  await page.waitForTimeout(1100);
}
