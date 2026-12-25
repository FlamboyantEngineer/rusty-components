// Interactions for the JSON schema showcase: in "Garden plan", put the caret just inside the
// out-of-range "soil" value and press Ctrl+Space, so the values the schema allows are listed,
// with the pointer moved away so no hover tip covers the list, at the positions the lab draws them
// in a 1100 px wide viewport (the shadcn flavor sits lower).
const positions = {
  reference: { soil: [173, 2367] },
  shadcn: { soil: [173, 2427] },
};

export const height = 2600;

export default async function interact(page, lab) {
  if (lab !== 'code-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { soil } = positions[flavor];
  await page.mouse.click(...soil);
  await page.waitForTimeout(200);
  await page.mouse.move(900, soil[1]);
  await page.waitForTimeout(800);
  await page.keyboard.press('Control+Space');
  await page.waitForTimeout(400);
}
