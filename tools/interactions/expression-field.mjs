// Interactions for the expression field showcase: in the mock host's "Area" field, type " * he"
// at the end, so the completion list offers "height" and the previous result shows as out of
// date, at the positions the lab draws them in a 1100 px wide viewport (the shadcn flavor sits
// lower).
const positions = {
  reference: { area: [200, 2386] },
  shadcn: { area: [200, 2681] },
};

export const height = 2800;

export default async function interact(page, lab) {
  if (lab !== 'expression-field') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { area } = positions[flavor];
  await page.mouse.click(...area);
  await page.waitForTimeout(200);
  await page.keyboard.press('End');
  await page.keyboard.type(' * he');
  await page.mouse.move(900, area[1]);
  await page.waitForTimeout(250);
}
