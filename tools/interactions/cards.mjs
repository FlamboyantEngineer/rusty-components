// Expands the collapsible card and selects a card in the grid before their screenshots, at the
// positions the labs draw them in a 1100 px wide viewport (reference stylesheet).
export default async function interact(page, lab) {
  if (lab === 'card') await page.mouse.click(481, 803);
  if (lab === 'card-grid') await page.mouse.click(306, 239);
  await page.waitForTimeout(300);
}
