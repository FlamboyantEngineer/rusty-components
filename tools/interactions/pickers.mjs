// Opens a list in the picker labs before their screenshots, at the positions the labs draw their
// fields in a 1100 px wide viewport (the shadcn flavor's controls are a little taller).
const positions = {
  reference: {
    combobox: { click: [170, 654], type: 'a' },
    'select-field': { click: [700, 258] },
    'select-tree-field': { click: [700, 275] },
    'date-time-field': { click: [148, 555] },
    'relative-date-field': { click: [108, 343] },
    'period-field': { click: [118, 443] },
    'time-zone-field': { click: [160, 258] },
    'color-field': { click: [86, 498] },
    'cascader-field': { click: [434, 275] },
    'people-picker': { click: [305, 258] },
    'file-upload': { click: [100, 250], times: 2 },
  },
  shadcn: {
    combobox: { click: [170, 672], type: 'a' },
    'select-field': { click: [700, 262] },
    'select-tree-field': { click: [700, 291] },
    'date-time-field': { click: [156, 614] },
    'relative-date-field': { click: [112, 395] },
    'period-field': { click: [124, 478] },
    'time-zone-field': { click: [160, 272] },
    'color-field': { click: [90, 540] },
    'cascader-field': { click: [434, 290] },
    'people-picker': { click: [305, 273] },
    'file-upload': { click: [100, 251], times: 2 },
  },
};

export default async function interact(page, lab) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const step = positions[flavor][lab];
  if (!step) return;
  for (let press = 0; press < (step.times ?? 1); press += 1) {
    await page.mouse.click(...step.click);
    await page.waitForTimeout(200);
  }
  if (step.type) await page.keyboard.type(step.type);
  await page.waitForTimeout(500);
}
