// Searches the emoji picker lab's first picker and moves into its results, then opens the
// picker of the "From a button" sample and searches it, before the screenshot. Positions are
// those the lab draws in a 1100 px wide viewport. EMOJI_ART=twemoji or EMOJI_ART=font first
// switches the first picker to the Twemoji images or the monochrome glyphs, for comparisons.
const positions = {
  reference: { search: [200, 329], button: [89, 830], art: { twemoji: [154, 257], font: [229, 257] } },
  shadcn: { search: [200, 329], button: [89, 830], art: { twemoji: [154, 257], font: [229, 257] } },
};

export default async function interact(page, lab) {
  if (lab !== 'emoji-picker') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { search, button, art } = positions[flavor];
  const choice = art[process.env.EMOJI_ART];
  if (choice) {
    await page.mouse.click(...choice);
    await page.waitForTimeout(300);
  }
  await page.mouse.click(...search);
  await page.keyboard.type('heart');
  await page.waitForTimeout(300);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(300);
  await page.mouse.click(...button);
  await page.waitForTimeout(500);
  await page.keyboard.type('cat');
  await page.waitForTimeout(600);
}
