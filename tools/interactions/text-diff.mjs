// Interactions for the text diff showcase: turn on the side-by-side layout, then press Next
// change twice so the shot shows the split panes with the second change current and focused, at
// the positions the lab draws them in a 1100 px wide viewport (the shadcn flavor sits lower).
const positions = {
  reference: { split: [56, 226], next: [969, 271] },
  shadcn: { split: [56, 233], next: [967, 282] },
};

export default async function interact(page, lab) {
  if (lab !== 'text-diff') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { split, next } = positions[flavor];
  await page.mouse.click(...split);
  await page.waitForTimeout(300);
  for (const _ of [1, 2]) {
    await page.mouse.click(...next);
    await page.waitForTimeout(300);
  }
  await page.mouse.move(600, 1000);
  await page.waitForTimeout(400);
}
