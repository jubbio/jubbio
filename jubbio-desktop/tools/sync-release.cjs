// Mirror the monorepo's desktop app into a checkout of the release repository:
//   node tools/sync-release.cjs <release-repo>/jubbio-desktop
// The release build reads translations and legal texts from its own shared/ copy, not from ../src,
// so those are mirrored too; a key missing there shows up in the app as its raw name.
const fs = require('node:fs')
const path = require('node:path')

const native = path.resolve(__dirname, '..')
const web = path.resolve(native, '../src')
const output = process.argv[2] && path.resolve(process.argv[2])
if (!output || !fs.existsSync(path.join(output, 'Cargo.toml')) || !fs.existsSync(web)) {
  throw new Error('Usage (from the monorepo): node tools/sync-release.cjs <release-repo>/jubbio-desktop')
}

const skipDir = /(^|\/)(target|release|\.git|node_modules|\.github|__pycache__)(\/|$)/
const skipFile = /(^|\/)(AYARLAR_|PARITY_|PERFORMANS_|REST_KULLANIMI_|GUVENLIK_)[^/]*\.md$|\.(pem|p12|pfx|key|exe|appx|msix|pdb|log)$|(^|\/)\.env|credentials\.json$/i
// maintained in the release repository itself
const keep = new Set(['build.rs', 'tools/export-desktop.cjs', 'tools/export-task-art.cjs'])

const walk = (dir, prefix = '') => fs.readdirSync(dir, { withFileTypes: true }).flatMap(entry => {
  const relative = prefix ? `${prefix}/${entry.name}` : entry.name
  if (skipDir.test(relative)) return []
  if (entry.isDirectory()) return walk(path.join(dir, entry.name), relative)
  // of the screen share tooling only what the export ships; the measurement reports stay private
  if (/^tools\/gpu-share\/(?!loopback\.ps1$|speech_quality\.py$)/.test(relative)) return []
  return entry.isFile() && !skipFile.test(relative) ? [relative] : []
})
const content = file => (fs.existsSync(file) ? fs.readFileSync(file).toString('latin1').replace(/\r\n/g, '\n') : null)
let copied = 0
const mirror = (from, to) => {
  if (content(from) === content(to)) return
  fs.mkdirSync(path.dirname(to), { recursive: true })
  fs.copyFileSync(from, to)
  copied++
}

for (const file of walk(native)) {
  if (!keep.has(file)) mirror(path.join(native, file), path.join(output, file))
}
for (const file of fs.readdirSync(path.join(web, 'i18n/locales'))) {
  mirror(path.join(web, 'i18n/locales', file), path.join(output, 'shared/i18n/locales', file))
}
for (const file of fs.readdirSync(path.join(web, 'data/stickers'))) {
  mirror(path.join(web, 'data/stickers', file), path.join(output, 'shared/data/stickers', file))
}
for (const file of require('./character-files.cjs')) {
  mirror(path.join(web, 'assets/characters', file), path.join(output, 'shared/assets/characters', file))
}
for (const file of ['terms-of-service.json', 'privacy-policy.json']) {
  mirror(path.join(web, 'data/legal', file), path.join(output, 'shared/data/legal', file))
}

// every literal tr("a.b") of the app must exist in the mirrored English strings
const english = JSON.parse(fs.readFileSync(path.join(output, 'shared/i18n/locales/en.json'), 'utf8'))
const known = key => {
  const value = key.split('.').reduce((node, part) => node?.[part], english)
  return value !== undefined ||
    ['_one', '_other'].some(suffix => `${key}${suffix}`.split('.').reduce((node, part) => node?.[part], english) !== undefined)
}
const missing = new Set()
for (const file of walk(path.join(output, 'src')).filter(name => name.endsWith('.rs') && !/tests?\.rs$/.test(name))) {
  const source = fs.readFileSync(path.join(output, 'src', file), 'utf8')
  for (const [, key] of source.matchAll(/i18n::(?:tr|format)\(\s*"([A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)+)"/g)) {
    if (!known(key)) missing.add(key)
  }
}
console.log(`copied ${copied}`)
if (missing.size) {
  console.log(`keys without an English string: ${[...missing].join(' ')}`)
}
