// Opens the custom levels' menu in the approval picker lab, at its trigger in an 1100 px window
// with the labs' outline.
export const outline = true;

const triggers = { reference: [354, 892], shadcn: [354, 910] };

export default async function interact(page) {
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...triggers[flavor]);
  await page.waitForTimeout(500);
}
