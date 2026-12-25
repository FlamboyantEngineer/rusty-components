// Hovers a value before each chart screenshot, so the shot shows its tooltip and active state:
// the third quarter's first bar in the chart lab and a day in the heatmap lab, where the labs
// draw them in an 1100 by 3200 viewport.
export const height = 3200;

export default async function interact(page, lab) {
  const targets = { chart: [571, 400], 'calendar-heatmap': [165, 355] };
  const target = targets[lab];
  if (target) {
    await page.mouse.move(target[0], target[1]);
    await page.waitForTimeout(300);
  }
}
