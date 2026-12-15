// Drives the comment thread lab before its screenshots: types "@c" in the discussion's reply box
// so its mention suggestions open.
const positions = {
  reference: { reply: [270, 607] },
  shadcn: { reply: [270, 645] },
};

export default async function interact(page, lab) {
  if (lab !== 'comment-thread') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...positions[flavor].reply);
  await page.keyboard.type('Thanks @c');
  await page.waitForTimeout(400);
}
