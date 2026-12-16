// Before the tabs lab's screenshot: closes Later by its mark, scrolls the long strip with the
// wheel, and opens Shared's tab menu (positions in a 1100 px wide viewport, per stylesheet).
const at = {
  reference: { later: [312, 381], shared: [377, 381], strip: [200, 611] },
  shadcn: { later: [322, 386], shared: [390, 386], strip: [200, 622] },
};

export default async function interact(page, lab) {
  if (lab !== 'tabs') return;
  const spot = page.url().includes('flavor=shadcn') ? at.shadcn : at.reference;
  await page.mouse.click(...spot.later);
  await page.waitForTimeout(300);
  await page.mouse.move(...spot.strip);
  for (let step = 0; step < 6; step += 1) {
    await page.mouse.wheel(0, 120);
    await page.waitForTimeout(80);
  }
  await page.waitForTimeout(600);
  await page.mouse.click(...spot.shared, { button: 'right' });
  await page.waitForTimeout(600);
}
