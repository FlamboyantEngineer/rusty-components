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
    'asset-picker': { click: [250, 345] },
    'signature-pad': { draw: [[70, 325], [76, 319], [82, 313], [88, 309], [94, 306], [100, 304], [106, 304], [112, 306], [118, 308], [124, 312], [130, 317], [136, 322], [142, 327], [148, 332], [154, 336], [160, 339], [166, 341], [172, 342], [178, 341], [184, 339], [190, 336], [196, 332], [202, 328], [208, 324], [214, 320], [220, 316], [226, 313], [232, 311], [238, 310], [244, 311], [250, 312], [256, 314], [262, 317], [268, 320], [274, 324], [280, 327], [286, 330], [292, 333], [298, 334], [304, 335], [310, 335]] },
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
    'asset-picker': { click: [250, 350] },
    'signature-pad': { draw: [[70, 341], [76, 335], [82, 329], [88, 325], [94, 322], [100, 320], [106, 320], [112, 322], [118, 324], [124, 328], [130, 333], [136, 338], [142, 343], [148, 348], [154, 352], [160, 355], [166, 357], [172, 358], [178, 357], [184, 355], [190, 352], [196, 348], [202, 344], [208, 340], [214, 336], [220, 332], [226, 329], [232, 327], [238, 326], [244, 327], [250, 328], [256, 330], [262, 333], [268, 336], [274, 340], [280, 343], [286, 346], [292, 349], [298, 350], [304, 351], [310, 351]] },
  },
};

export default async function interact(page, lab) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const step = positions[flavor][lab];
  if (!step) return;
  if (step.draw) {
    // One pointer stroke through the points, as a person signs.
    await page.mouse.move(...step.draw[0]);
    await page.mouse.down();
    for (const point of step.draw.slice(1)) {
      await page.mouse.move(...point);
      await page.waitForTimeout(16);
    }
    await page.mouse.up();
    await page.mouse.move(700, 60);
    await page.waitForTimeout(500);
    return;
  }
  for (let press = 0; press < (step.times ?? 1); press += 1) {
    await page.mouse.click(...step.click);
    await page.waitForTimeout(200);
  }
  if (step.type) await page.keyboard.type(step.type);
  await page.waitForTimeout(500);
}
