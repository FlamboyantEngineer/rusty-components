// Interactions for the display labs' showcase, at the positions the labs draw in a 1100 by 1300
// viewport: copy a value, open the collapsible section, rest on a cut label.
const actions = {
  'copy-button': async (page) => page.mouse.click(198, 226),
  'section-header': async (page) => page.mouse.click(99, 602),
  label: async (page) => {
    await page.mouse.move(120, 358);
    await page.mouse.move(140, 358);
    await page.waitForTimeout(900);
  },
};

export default async function interact(page, lab) {
  await actions[lab]?.(page);
}
