// Drives the chat voice lab before its screenshots: starts voice, asks for a long piece of work by
// voice, then has both sides speak at once.
export const height = 1900;

const positions = {
  start: [934, 787],
  tests: [118, 833],
  both: [551, 833],
};

export default async function interact(page, lab) {
  if (lab !== 'chat-voice') return;
  await page.mouse.click(...positions.start);
  await page.waitForTimeout(2200);
  await page.mouse.click(...positions.tests);
  await page.waitForTimeout(6000);
  await page.mouse.click(...positions.both);
  await page.waitForTimeout(1700);
}
