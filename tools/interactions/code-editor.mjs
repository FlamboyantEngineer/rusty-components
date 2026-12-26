// Interactions for the code editor showcase: press Format in "Garden settings", open the find row over "Planting notes" with the
// query "kale", type "w" on the last line of "Completing script" so its completion list opens,
// then rest the pointer on the misspelt name in "Checked script" so its hover tip shows, at the
// positions the lab draws them in a 1100 px wide viewport (the shadcn flavor sits lower).
const positions = {
  reference: { format: [73, 1645], notes: [300, 1370], completing: [200, 1000], problem: [312, 671] },
  shadcn: { format: [73, 1670], notes: [300, 1420], completing: [200, 1012], problem: [310, 680] },
};

export const height = 1800;

export default async function interact(page, lab) {
  if (lab !== 'code-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { format, notes, completing, problem } = positions[flavor];
  await page.mouse.click(...format);
  await page.waitForTimeout(300);
  await page.mouse.click(...notes);
  await page.waitForTimeout(200);
  await page.keyboard.press('Control+f');
  await page.waitForTimeout(300);
  await page.keyboard.type('kale');
  await page.waitForTimeout(300);
  await page.mouse.click(...completing);
  await page.waitForTimeout(200);
  await page.keyboard.type('w');
  await page.waitForTimeout(300);
  await page.mouse.move(...problem);
  await page.waitForTimeout(500);
}
