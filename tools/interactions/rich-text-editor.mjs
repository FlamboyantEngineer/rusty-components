// Drives the rich text editor lab before its screenshots, in a 1100 by 1900 viewport (the shadcn
// flavor's text sits a little lower): clicks after "next year." in the first paragraph, types a
// sentence with a Markdown bold shortcut, then shift-clicks back to "early" so the selection
// shows over formatted text.
const positions = {
  reference: { end: [664, 319], early: [182, 319] },
  shadcn: { end: [664, 333], early: [182, 333] },
};

export const height = 1900;

export default async function (page, lab) {
  if (lab !== 'rich-text-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { end, early } = positions[flavor];
  await page.mouse.click(...end);
  await page.waitForTimeout(200);
  await page.keyboard.press('Enter');
  await page.keyboard.type('Typed here: **bold** and *italic* as you type.', { delay: 20 });
  await page.waitForTimeout(200);
  await page.keyboard.down('Shift');
  await page.mouse.click(...early);
  await page.keyboard.up('Shift');
}
