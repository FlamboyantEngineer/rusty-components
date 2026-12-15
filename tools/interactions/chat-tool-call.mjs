// Drives the chat tool call lab before its screenshots: opens the failed call to its error, then
// the first call to its arguments and result (the lower one first, so the upper one does not move
// it).
const positions = {
  reference: { failed: [150, 600], first: [150, 286] },
  shadcn: { failed: [150, 628], first: [150, 297] },
};

export default async function interact(page, lab) {
  if (lab !== 'chat-tool-call') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...positions[flavor].failed);
  await page.waitForTimeout(300);
  await page.mouse.click(...positions[flavor].first);
  await page.waitForTimeout(300);
  await page.mouse.move(1050, 1200);
  await page.waitForTimeout(300);
}
