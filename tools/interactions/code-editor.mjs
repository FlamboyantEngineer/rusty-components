// Interactions for the code editor showcase: open the find row over "Planting notes" with the
// query "kale", then rest the pointer on the misspelt name in "Checked script" so its hover tip
// shows, at the positions the lab draws them in a 1100 px wide viewport (the shadcn flavor sits
// lower).
const positions = {
  reference: { notes: [300, 1040], problem: [312, 671] },
  shadcn: { notes: [300, 1080], problem: [310, 680] },
};

export default async function interact(page, lab) {
  if (lab !== 'code-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { notes, problem } = positions[flavor];
  await page.mouse.click(...notes);
  await page.waitForTimeout(200);
  await page.keyboard.press('Control+f');
  await page.waitForTimeout(300);
  await page.keyboard.type('kale');
  await page.waitForTimeout(300);
  await page.mouse.move(...problem);
  await page.waitForTimeout(500);
}
