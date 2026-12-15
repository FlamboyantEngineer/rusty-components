// Opens the person card of the attribution lab's first "card" sample before its screenshot, at
// the position the lab draws its name in a 1100 px wide viewport (the shadcn flavor's type is a
// little larger).
const positions = {
  reference: [786, 260],
  shadcn: [797, 269],
};

export default async function interact(page, lab) {
  if (lab !== 'attribution') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const [x, y] = positions[flavor];
  await page.mouse.click(x, y);
  await page.waitForTimeout(600);
}
