// Drives the message composer lab before its screenshots: types into the assistant chat, picks a
// person from the `@` list so they become a pill, then types another `@` so the list shows.
const positions = {
  reference: { input: [300, 326] },
  shadcn: { input: [300, 331] },
};

export default async function interact(page, lab) {
  if (lab !== 'message-composer') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...positions[flavor].input);
  await page.keyboard.type('Ask @be', { delay: 30 });
  await page.waitForTimeout(200);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  await page.keyboard.type('and @', { delay: 30 });
  await page.waitForTimeout(400);
}
