// Writes latest-linux.yml next to Jubbio.AppImage: the feed the app's updater reads (`src/updater/feed.rs`), in the flat shape
// electron-builder writes: version, the file with its SHA-512 (base64) and size, then path / sha512 of it.
//
//   node tools/linux/feed.cjs <version> [dir]
const fs = require('fs')
const path = require('path')
const crypto = require('crypto')

const version = process.argv[2]
const dir = path.resolve(process.argv[3] || 'release')
if (!version) {
  console.error('usage: node tools/linux/feed.cjs <version> [dir]')
  process.exit(1)
}

const name = 'Jubbio.AppImage'
const file = path.join(dir, name)
if (!fs.existsSync(file)) throw new Error(`missing ${name} in ${dir}`)
const bytes = fs.readFileSync(file)
const sha512 = crypto.createHash('sha512').update(bytes).digest('base64')
const lines = [
  `version: ${version}`,
  'files:',
  `  - url: ${name}`,
  `    sha512: ${sha512}`,
  `    size: ${bytes.length}`,
  `path: ${name}`,
  `sha512: ${sha512}`,
  `releaseDate: '${new Date().toISOString()}'`,
  '',
]
fs.writeFileSync(path.join(dir, 'latest-linux.yml'), lines.join('\n'))
console.log(`latest-linux.yml: ${name}, ${bytes.length} bytes, version ${version}`)
