// Drives the message composer lab before its screenshots: types a line into the assistant chat
// and opens its "+" menu, which opens above the composer.
const positions = {
  reference: { input: [300, 309], plus: [60, 345] },
  shadcn: { input: [300, 312], plus: [60, 350] },
};

export default async function interact(page, lab) {
  if (lab !== 'message-composer') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...positions[flavor].input);
  await page.keyboard.type('Should the loaf rest longer?');
  await page.waitForTimeout(200);
  await page.mouse.click(...positions[flavor].plus);
  await page.waitForTimeout(400);
}
