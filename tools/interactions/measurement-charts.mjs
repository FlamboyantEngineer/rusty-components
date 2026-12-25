// Before each measurement chart screenshot: hovers an event in the event chart lab, so the shot
// shows its tooltip, and selects the peak-to-peak row of the stacked linked chart's readings, so
// the shot rings each channel's lowest and highest sample. Positions are where the labs draw them
// in an 1100 px wide viewport.
export const height = 1500;

export default async function interact(page, lab) {
  if (lab === 'event-chart') {
    await page.mouse.move(352, 284);
  } else if (lab === 'linked-line-chart') {
    await page.mouse.click(95, 1013);
    await page.mouse.move(1060, 1400);
  }
  await page.waitForTimeout(300);
}
