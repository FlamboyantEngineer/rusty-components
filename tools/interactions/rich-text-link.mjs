// Drives the rich text editor lab before its screenshots, in a 1100 by 1100 viewport: double
// clicks "guide" in the "planting guide" link, then opens the format toolbar's link editor, which
// holds the link's address.
const positions = {
  reference: { word: [585, 390], link: [419, 294] },
  shadcn: { word: [585, 408], link: [449, 311] },
};

export const height = 1100;

export default async function (page, lab) {
  if (lab !== 'rich-text-editor') return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  const { word, link } = positions[flavor];
  await page.mouse.dblclick(...word);
  await page.waitForTimeout(300);
  await page.mouse.click(...link);
  await page.waitForTimeout(500);
}
