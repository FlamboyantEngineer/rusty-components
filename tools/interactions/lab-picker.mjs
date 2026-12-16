// The lab picker in the bar: opens it before the button lab's shot, and opens it and searches
// for "chart" before the event chart lab's shot.
const trigger = { x: 300, y: 35 };

export default async function interact(page, lab) {
  await page.mouse.click(trigger.x, trigger.y);
  await page.waitForTimeout(300);
  if (lab === 'event-chart') {
    await page.keyboard.type('chart', { delay: 40 });
  }
}
