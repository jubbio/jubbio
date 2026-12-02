// Writes latest-mac.yml next to the macOS artifacts: the feed the app's updater reads (`src/updater/feed.rs`), in the flat shape
// electron-builder writes: version, the files with their SHA-512 (base64) and size, then path / sha512 of the first one.
// The update archives (.zip) come first, the installers (.dmg) after them.
//
//   node tools/macos/feed.cjs <version> [dir]
const fs = require('fs')
const path = require('path')
const crypto = require('crypto')

const version = process.argv[2]
const dir = path.resolve(process.argv[3] || 'release')
if (!version) {
  console.error('usage: node tools/macos/feed.cjs <version> [dir]')
  process.exit(1)
}

const names = ['zip', 'dmg'].flatMap(extension => ['arm64', 'x64'].map(arch => `Jubbio-${arch}.${extension}`))
const files = names.map(name => {
  const file = path.join(dir, name)
  if (!fs.existsSync(file)) throw new Error(`missing ${name} in ${dir}`)
  const bytes = fs.readFileSync(file)
  return { url: name, sha512: crypto.createHash('sha512').update(bytes).digest('base64'), size: bytes.length }
})

const lines = [`version: ${version}`, 'files:']
for (const file of files) lines.push(`  - url: ${file.url}`, `    sha512: ${file.sha512}`, `    size: ${file.size}`)
lines.push(`path: ${files[0].url}`, `sha512: ${files[0].sha512}`, `releaseDate: '${new Date().toISOString()}'`, '')
fs.writeFileSync(path.join(dir, 'latest-mac.yml'), lines.join('\n'))
console.log(`latest-mac.yml: ${files.length} files, version ${version}`)
