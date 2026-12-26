// Drives the rich text editor lab before its screenshots, in a 1100 by 1100 viewport (the shadcn
// flavor's text sits lower): puts the caret after "A line after a hard break.", starts a new paragraph and
// types "/h", so the slash menu lists the headings.
const positions = {
  reference: { end: [300, 840] },
  shadcn: { end: [300, 878] },
};

export const height = 1100;

export default async function (page, lab) {
  if (lab !== 'rich-text-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...positions[flavor].end);
  await page.waitForTimeout(200);
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('/h', { delay: 60 });
  await page.waitForTimeout(400);
}
