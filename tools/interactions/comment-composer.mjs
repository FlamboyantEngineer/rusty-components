// Drives the comment composer lab before its screenshots: posts in the slow composer so its
// button spins, then types "@b" after the mention sample's text so its suggestions open.
const positions = {
  reference: { slow: [250, 480], mentions: [445, 1040] },
  shadcn: { slow: [250, 498], mentions: [445, 1088] },
};

export default async function interact(page, lab) {
  if (lab !== 'comment-composer') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const at = positions[flavor];
  await page.mouse.click(...at.slow);
  await page.keyboard.type('Saving this reply');
  await page.keyboard.press('Control+Enter');
  await page.mouse.click(...at.mentions);
  await page.keyboard.press('End');
  await page.keyboard.type(' @b');
  await page.waitForTimeout(400);
}
