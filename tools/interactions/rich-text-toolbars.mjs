// Drives the rich text editor lab before its screenshots, in a 1100 by 1100 viewport (the shadcn
// flavor's text sits a little lower): ticks "Plant the onion sets", then drags over "as soon as
// the soil" in the first paragraph, so the format toolbar shows the selection's state and the
// selection toolbar floats above it.
const positions = {
  reference: { task: [63, 481], from: [182, 369], to: [306, 369] },
  shadcn: { task: [63, 500], from: [182, 387], to: [306, 387] },
};

export const height = 1100;

export default async function (page, lab) {
  if (lab !== 'rich-text-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { task, from, to } = positions[flavor];
  await page.mouse.click(...task);
  await page.waitForTimeout(200);
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(to[0], to[1], { steps: 8 });
  await page.mouse.up();
  await page.waitForTimeout(400);
}
