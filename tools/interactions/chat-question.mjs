// Drives the chat question lab before its screenshots: chooses the recommended option, so the
// chosen row and its preview show.
const positions = {
  reference: { wheat: [150, 500] },
  shadcn: { wheat: [150, 500] },
};

export const height = 1500;

export default async function interact(page, lab) {
  if (lab !== 'chat-question') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...positions[flavor].wheat);
  await page.waitForTimeout(400);
  await page.mouse.move(1050, 1400);
  await page.waitForTimeout(400);
}
