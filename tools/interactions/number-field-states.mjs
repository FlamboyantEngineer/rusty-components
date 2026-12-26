// Puts the number field lab's samples in their states before the screenshot, in a 1100 by 1500
// viewport: Level 2 left above its maximum, Limit left above its bound, Gain stepped twice, and
// Level 1 holding a partial `-` draft with focus still in it.
const at = async (page, x, y, keys) => {
  await page.mouse.click(x, y);
  await page.waitForTimeout(150);
  for (const key of keys) {
    if (/^[A-Z]/.test(key)) await page.keyboard.press(key);
    else await page.keyboard.type(key);
    await page.waitForTimeout(80);
  }
};

export const height = 1500;

export default async function interact(page, lab) {
  if (lab !== 'number-field') return;
  // Where the inputs sit: shadcn/ui's taller controls and looser field spacing move them down.
  const y = page.url().includes('flavor=shadcn')
    ? { level1: 337, level2: 474, gain: 712 }
    : { level1: 321, level2: 432, gain: 643 };
  await at(page, 160, y.level2, ['Control+A', '6005', 'Tab']);
  await at(page, 460, y.gain, ['Control+A', '75.25', 'Tab']);
  await page.mouse.click(306, y.gain);
  await page.waitForTimeout(120);
  await page.mouse.click(306, y.gain);
  await at(page, 160, y.level1, ['Control+A', '-']);
  await page.waitForTimeout(300);
}
