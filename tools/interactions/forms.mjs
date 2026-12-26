// Drives the form labs before their screenshots, in a 1100 by 1400 viewport (the shadcn flavor's
// controls are a little taller): steps the find bar to its second match and opens its options
// menu, in the search pane chooses the second result and shows the replace controls, and submits
// the form so its fields and problem list show their validation; selects a form layout node; opens the property panel's
// Shadow card; presses Next on the empty first step of the wizard and the first question of the
// questionnaire so both show why they stay; opens the filter bar's Status editor; opens the
// command palette with Ctrl+K and types "o".
const positions = {
  reference: {
    'find-bar': [
      [405, 223],
      [432, 223],
    ],
    'search-pane': [
      [300, 313],
      [52, 223],
    ],
    form: [[97, 783]],
    'form-layout': [[300, 477]],
    'property-panel': [[100, 822]],
    wizard: [[636, 533]],
    questionnaire: [[536, 462]],
    'filter-bar': [[380, 233]],
  },
  shadcn: {
    'find-bar': [
      [405, 249],
      [432, 249],
    ],
    'search-pane': [
      [300, 345],
      [54, 249],
    ],
    form: [[100, 885]],
    'form-layout': [[300, 519]],
    'property-panel': [[101, 841]],
    wizard: [[635, 579]],
    questionnaire: [[535, 474]],
    'filter-bar': [[380, 241]],
  },
};

const typed = { 'command-palette': 'o' };

export const height = 1400;

export default async function interact(page, lab) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  if (lab in typed) {
    await page.mouse.click(1000, 400);
    await page.keyboard.press('Control+K');
    await page.waitForTimeout(300);
    await page.keyboard.type(typed[lab]);
  }
  for (const [x, y] of positions[flavor][lab] ?? []) {
    await page.mouse.click(x, y);
    await page.waitForTimeout(200);
  }
  await page.waitForTimeout(300);
}
