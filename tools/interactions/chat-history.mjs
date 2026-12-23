// Open the Assistant preset's history in the Chat lab at --width 1280 --height 880.
// Its points count the outline at the page's left.
export const outline = true;

export default async function interact(page, lab) {
  if (lab !== 'chat') return;
  const shadcn = page.url().includes('flavor=shadcn');
  await page.mouse.click(...(shadcn ? [1158, 318] : [1164, 306]));
  await page.waitForTimeout(500);
}
