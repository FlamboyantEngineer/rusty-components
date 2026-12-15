// Selects rows in the list view lab before its screenshots, at the positions the lab draws them
// in a 1100 px wide viewport (reference stylesheet): a checkbox in the toggled list and a row in
// the replaced list, then hovers a reorderable row.
export default async function interact(page, lab) {
  if (lab !== 'list-view') return;
  await page.mouse.click(56, 316);
  await page.waitForTimeout(200);
  await page.mouse.click(116, 653);
  await page.waitForTimeout(200);
  await page.mouse.move(300, 993);
  await page.waitForTimeout(400);
}
