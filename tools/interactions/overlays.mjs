// Interactions for the overlay labs' showcase, at the positions the labs draw in a 1100 by 900
// viewport (the shadcn flavor's controls are a little taller): open a popover with an arrow, rest
// on a hover card trigger, open a dialog, a drawer and a tour, and raise three toasts.
const positions = {
  reference: {
    popover: [[175, 228]],
    'hover-card': [[85, 228]],
    dialog: [[87, 266]],
    drawer: [[90, 300]],
    toast: [[62, 228], [293, 228], [406, 228]],
    tour: [[92, 228]],
  },
  shadcn: {
    popover: [[181, 233]],
    'hover-card': [[85, 233]],
    dialog: [[90, 275]],
    drawer: [[93, 315]],
    toast: [[63, 233], [305, 233], [424, 233]],
    tour: [[95, 233]],
  },
};

export const height = 900;

export default async function interact(page, lab) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const points = positions[flavor][lab] ?? [];
  for (const [x, y] of points) {
    if (lab === 'hover-card') {
      await page.mouse.move(x - 10, y);
      await page.mouse.move(x, y);
      await page.waitForTimeout(1200);
    } else {
      await page.mouse.click(x, y);
      await page.waitForTimeout(250);
    }
  }
  await page.waitForTimeout(600);
}
