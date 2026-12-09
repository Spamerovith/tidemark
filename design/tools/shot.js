const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 1 });
  for (const n of ['A1-Main','A2-Map','B1-Main','B2-Map','C1-Main','C2-Map']) {
    await p.goto('file:///tmp/claude-0/s/902080988843/scratchpad/root/project/' + n + '.dc.html', { waitUntil: 'domcontentloaded' });
    await p.waitForTimeout(300);
    await p.screenshot({ path: '/tmp/claude-0/s/902080988843/scratchpad/shots/' + n + '.png' });
  }
  await b.close();
})();
