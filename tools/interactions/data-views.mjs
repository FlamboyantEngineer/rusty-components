// Opens a crowded day's `+n more` list in the calendar view lab before its screenshots, at the
// position the lab draws it in a 1100 px wide viewport (the shadcn flavor's rows sit lower).
const positions = {
  reference: { 'calendar-view': [476, 541] },
  shadcn: { 'calendar-view': [478, 556] },
};

export default async function interact(page, lab) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const click = positions[flavor][lab];
  if (!click) return;
  await page.mouse.click(...click);
  await page.waitForTimeout(500);
}
