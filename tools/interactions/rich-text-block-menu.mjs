// Drives the rich text editor lab before its screenshots, in a 1100 by 1100 viewport (the shadcn
// flavor's text sits lower): hovers the "Order of planting" heading so its block handle shows,
// opens the block menu and points at "Turn into" to open its submenu.
const positions = {
  reference: { heading: [140, 556], menu: [67, 556] },
  shadcn: { heading: [140, 594], menu: [67, 594] },
};

export const height = 1100;

export default async function (page, lab) {
  if (lab !== 'rich-text-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { heading, menu } = positions[flavor];
  await page.mouse.move(...heading);
  await page.waitForTimeout(300);
  await page.mouse.move(...menu);
  await page.waitForTimeout(200);
  await page.mouse.click(...menu);
  await page.waitForTimeout(400);
  await page.mouse.move(menu[0] + 40, menu[1] + 30, { steps: 4 });
  await page.waitForTimeout(400);
}
