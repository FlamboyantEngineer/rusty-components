// Drives the chat message actions and model picker labs before their screenshots: rates the
// bar's reply as bad, so the feedback details show, and opens the model picker's menu.
const positions = {
  'chat-message-actions': { reference: [105, 226], shadcn: [105, 226] },
  'chat-model-picker': { reference: [485, 280], shadcn: [485, 280] },
};

export default async function interact(page, lab) {
  const spot = positions[lab];
  if (!spot) return;
  const flavor = page.url().includes('flavor=shadcn') ? 'shadcn' : 'reference';
  await page.mouse.click(...spot[flavor]);
  await page.waitForTimeout(500);
}
