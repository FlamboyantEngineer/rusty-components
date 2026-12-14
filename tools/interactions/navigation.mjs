// Opens the navigation labs' popups and tooltips before their screenshots, at the positions the
// labs draw them in a 1100 px wide viewport (reference stylesheet).
const hover = async (page, x, y) => {
  await page.mouse.move(x - 8, y);
  await page.mouse.move(x, y);
  await page.waitForTimeout(900);
};

const actions = {
  breadcrumb: async (page) => page.mouse.click(106, 574),
  'navigation-menu': async (page) => page.mouse.click(139, 228),
  'action-row': async (page) => hover(page, 943, 264),
  'reaction-bar': async (page) => hover(page, 62, 226),
  'zoom-control': async (page) => page.mouse.click(268, 226),
};

export default async function interact(page, lab) {
  await actions[lab]?.(page);
}
