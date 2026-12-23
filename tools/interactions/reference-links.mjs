// Drives the Chat parts lab before its screenshots: rests the pointer on the first reference's
// diagram editor link, so its tooltip shows.
const positions = { reference: [580, 463], shadcn: [588, 477] };

// Its points count the outline at the page's left.
export const outline = true;

export default async function interact(page) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const [x, y] = positions[flavor];
  await page.mouse.move(x - 20, y);
  await page.mouse.move(x, y, { steps: 4 });
  await page.waitForTimeout(1200);
}
