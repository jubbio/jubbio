// Export the original React CSS artwork with Chromium's font, shadow and perspective rendering.
// Development-only: the native executable embeds the resulting PNGs and needs no browser.
const fs = require('node:fs');
const path = require('node:path');
let chromium;
try { ({ chromium } = require('playwright-core')); }
catch { ({ chromium } = require(path.join(process.env.APPDATA, 'npm/node_modules/@playwright/cli/node_modules/playwright-core'))); }
const root = path.resolve(__dirname, '../..');
const assets = path.join(root, 'jubbio-gpui/assets/tasks');
const css = fs.readFileSync(path.join(root, 'src/components/app/TasksContent.module.css'), 'utf8');
const data = (file, type) => `data:${type};base64,${fs.readFileSync(path.join(root, file)).toString('base64')}`;
const font = data('jubbio-gpui/assets/fonts/inter/Inter-Variable.ttf', 'font/ttf');
const emblem = data('jubbio-gpui/assets/icons/nexus.png', 'image/png');
const user = fs.readFileSync(path.join(root, 'jubbio-gpui/assets/icons/solar-user-rounded-bold-duotone.svg'), 'utf8');
const escape = value => value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

(async () => {
  const browser = await chromium.launch({ channel: 'msedge', headless: true });
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 4 });
    const page = await context.newPage();
    const base = `<style>${css}\n@font-face{font-family:Inter;src:url('${font}');font-weight:100 900}
      *{box-sizing:border-box}html,body{margin:0;background:transparent;font-family:Inter}
      #capture{width:210px;height:132px;position:relative}
      #capture .rewardArtwork{width:210px;height:132px;margin:0;background:transparent!important;overflow:visible}
      #capture .rewardArtwork::before{display:none}
      #friends{position:relative;width:260px;height:182px}
      #friends .friendArt{left:20px;top:20px;right:auto;bottom:auto}
    </style>`;
    const languages = ['tr', 'en', 'az', 'uz', 'es', 'ru', 'de', 'nl', 'el', 'pl', 'fr', 'pt', 'uk'];
    let count = 0;
    for (const language of process.argv.includes('--decorations-only') ? [] : languages) {
      const locale = JSON.parse(fs.readFileSync(path.join(root, `src/i18n/locales/${language}.json`), 'utf8'));
      for (const days of [3, 7, 30]) {
        const label = escape(locale.tasks.passDays.replace('{{days}}', String(days)));
        const tier = days <= 3 ? 'short' : days <= 7 ? 'week' : 'month';
        for (const featured of [false, true]) {
          await page.setContent(`${base}<div id="capture" class="${featured ? 'featured' : ''}">
            <div class="rewardArtwork" data-tier="${tier}"><div class="nexusPass">
              <span class="passBrand">NEXUS</span><img class="passStar" src="${emblem}"/>
              <span class="passDuration">${label}</span>
            </div></div></div>`);
          await page.evaluate(async () => { await document.fonts.ready; await Promise.all([...document.images].map(image => image.decode())); });
          await page.locator('#capture').screenshot({ path: path.join(assets, `pass-${featured ? 'featured-' : ''}${days}-${language}.png`), omitBackground: true });
          count++;
        }
      }
    }
    await page.setContent(`${base}<div id="friends"><div class="friendArt"><span class="friendTile">${user}</span><span class="friendTile">${user}</span></div></div>`);
    await page.locator('#friends').screenshot({ path: path.join(assets, 'invite-friends.png'), omitBackground: true });
    console.log(`Exported ${count} localized pass PNGs and the invitation artwork at 4x resolution.`);
    await context.close();
  } finally { await browser.close(); }
})().catch(error => { console.error(error.message); process.exitCode = 1; });
