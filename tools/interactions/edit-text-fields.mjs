// Edits the text field lab before its screenshot, where the lab draws its fields in a 1100 by
// 2700 viewport: types into Host and Code (leaving Code shows its blur-mode check), then leaves
// focus in an edited First name, so the shot shows dirty, focused and restorable fields.
export const height = 2700;

export default async function interact(page, lab) {
  if (lab !== 'text-field') return;
  const edit = async (x, y, text) => {
    await page.mouse.click(x, y);
    await page.waitForTimeout(150);
    await page.keyboard.type(text);
    await page.waitForTimeout(150);
  };
  await edit(170, 496, 'a');
  await edit(446, 602, '1');
  await edit(160, 257, '-edited');
  await page.waitForTimeout(300);
}
