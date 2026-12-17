// Before the split tabs lab's screenshot: drags Lighthouse onto the bottom edge of the right
// view (splitting it top-bottom), then holds Details over the right edge of its own view so the
// drop indicator and the dragged chip show (positions in a 1100 px wide viewport).
const at = {
  reference: { lighthouse: [181, 259], bottomEdge: [750, 525], details: [148, 661], rightEdge: [950, 740] },
  shadcn: { lighthouse: [181, 262], bottomEdge: [750, 528], details: [150, 666], rightEdge: [950, 745] },
};

async function drag(page, from, to, release) {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(...to, { steps: 12 });
  await page.waitForTimeout(200);
  if (release) await page.mouse.up();
  await page.waitForTimeout(400);
}

export default async function interact(page, lab) {
  if (lab !== 'split-tabs') return;
  const spot = page.url().includes('flavor=shadcn') ? at.shadcn : at.reference;
  await drag(page, spot.lighthouse, spot.bottomEdge, true);
  await drag(page, spot.details, spot.rightEdge, false);
}
