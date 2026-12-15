// Drives the message scroller lab before its screenshots: adds a prompt and grows its reply, so
// the prompt is anchored at the top of the view and the jump button to the start shows.
const positions = {
  reference: { add: [210, 261], grow: [307, 261] },
  shadcn: { add: [210, 261], grow: [307, 261] },
};

export default async function interact(page, lab) {
  if (lab !== 'message-scroller') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...positions[flavor].add);
  await page.waitForTimeout(300);
  await page.mouse.click(...positions[flavor].grow);
  await page.waitForTimeout(300);
  await page.mouse.move(1050, 700);
  await page.waitForTimeout(300);
}
