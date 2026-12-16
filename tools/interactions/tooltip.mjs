// Hovers the tooltip lab's "Hover me" button, at the position the lab draws it in a 1100 px wide
// viewport, and waits past the tooltip delay so the hint shows above the button.
export default async function interact(page, lab) {
  if (lab !== 'tooltip') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const [x, y] = flavor === 'shadcn' ? [121, 230] : [119, 228];
  await page.mouse.move(x, y);
  await page.waitForTimeout(400);
  await page.mouse.move(x + 2, y);
  await page.waitForTimeout(900);
}
