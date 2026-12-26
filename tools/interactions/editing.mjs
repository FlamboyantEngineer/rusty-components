// Drives the editing labs before their screenshots, in a 1100 by 900 viewport: saves one inline
// edit by leaving it for another, typed into with its buttons, moves keyboard focus between tags, and types a
// duplicate into a tags input so the shot shows its refusal.
export const height = 900;

export default async function interact(page, lab) {
  const pause = () => page.waitForTimeout(200);
  if (lab === 'inline-edit') {
    await page.mouse.click(95, 265);
    await pause();
    await page.keyboard.type('Quarterly plan, revised');
    await pause();
    await page.mouse.click(406, 265);
    await pause();
    await page.keyboard.type('A short line');
    await pause();
  } else if (lab === 'tag-group') {
    await page.mouse.click(68, 244);
    await pause();
    await page.keyboard.press('ArrowRight');
    await pause();
    await page.keyboard.press('ArrowRight');
    await pause();
  } else if (lab === 'tags-input') {
    await page.mouse.click(260, 258);
    await pause();
    await page.keyboard.type('notes, Draft,');
    await pause();
  }
  await page.waitForTimeout(300);
}
