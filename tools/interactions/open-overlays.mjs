// The showcase's default interactions: open each overlay lab's popup before its screenshot, at
// the positions the labs draw their triggers in a 1100 by 1300 viewport.
const actions = {
  'dropdown-menu': async (page) => page.mouse.click(163, 228),
  select: async (page) => page.mouse.click(97, 343),
  menubar: async (page) => page.mouse.click(58, 225),
  'context-menu': async (page) => page.mouse.click(300, 240, { button: 'right' }),
  tooltip: async (page) => {
    await page.mouse.move(200, 228);
    await page.mouse.move(214, 228);
    await page.waitForTimeout(900);
  },
};

export default async function interact(page, lab) {
  await actions[lab]?.(page);
}
