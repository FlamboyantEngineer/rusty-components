// Drives the chat transcript lab before its screenshots: rests the pointer on a received message
// so its actions bar shows over the bubble's corner.
const positions = {
  reference: { message: [221, 384] },
  shadcn: { message: [220, 387] },
};

export default async function interact(page, lab) {
  if (lab !== 'chat-transcript') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.move(...positions[flavor].message);
  await page.waitForTimeout(300);
}
