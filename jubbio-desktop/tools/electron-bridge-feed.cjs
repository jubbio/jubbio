// Builds the update folders that move people from the Electron app to this client.
//
//   node tools/electron-bridge-feed.cjs --installer release/Jubbio-Setup.exe --version 4.0.0 --out release/electron-feed
//   node tools/electron-bridge-feed.cjs --mac release --version 4.0.0 --out release/electron-feed-mac
//   node tools/electron-bridge-feed.cjs --linux release --version 4.0.0 --out release/electron-feed-linux
//
// The Electron app (electron-updater, "generic" provider) reads https://cdn.jubbio.com/downloads/latest.yml (Windows),
// latest-mac.yml or latest-linux.yml, downloads the file the feed names and installs it with its own mechanism:
//
//   Windows  runs the installer (`packaging/windows/installer.nsi`), which replaces the Electron files
//   macOS    unpacks the .zip and swaps the app bundle (`Jubbio-arm64.zip`, `Jubbio-x64.zip`: the Electron updater picks
//            the arm64 file on Apple Silicon by that word in the name); the bundle is signed with the same identity and has
//            the same bundle id as the Electron app, which is what the swap checks
//   Linux    replaces the running AppImage (`Jubbio.AppImage`); deb/rpm installs of the Electron app are not covered
//
// Every folder written here has the CDN's layout:
//
//   <out>/v<version>/<files>
//   <out>/latest[-mac|-linux].yml   (the Electron updater's format: version, files with sha512 in base64 and size)
//
// Upload `v<version>/` first and the .yml last, so that no client sees the new version before its files are there. Keep the
// older `v*/` folders; delete nothing. No .blockmap is written: without one electron-updater downloads the whole file.
//
// `--check <latest*.yml>` verifies a written feed against the files next to it (hash, size, version, file names).
const fs = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')

const args = process.argv.slice(2)
const option = name => {
  const index = args.indexOf(`--${name}`)
  return index >= 0 ? args[index + 1] : undefined
}

const sha512 = file => crypto.createHash('sha512').update(fs.readFileSync(file)).digest('base64')

const check = option('check')
if (check) {
  const feed = path.resolve(check)
  const lines = fs.readFileSync(feed, 'utf8').split(/\r?\n/)
  const top = key => lines.find(line => line.startsWith(`${key}: `))?.slice(key.length + 2).trim().replace(/^'|'$/g, '')
  const version = top('version')
  const entries = []
  for (let i = 0; i < lines.length; i++) {
    const url = lines[i].match(/^ {2}- url: (.+)$/)?.[1].trim()
    if (url) entries.push({ url, sha512: lines[i + 1]?.match(/^ {4}sha512: (.+)$/)?.[1], size: lines[i + 2]?.match(/^ {4}size: (\d+)$/)?.[1] })
  }
  const failures = []
  if (!/^\d+\.\d+\.\d+$/.test(version ?? '')) failures.push(`unexpected version ${version}`)
  if (entries.length === 0) failures.push('no files listed')
  for (const entry of entries) {
    if (!new RegExp(`^v${version?.replaceAll('.', '\\.')}/[A-Za-z0-9._-]+$`).test(entry.url)) {
      failures.push(`${entry.url}: not in the v${version}/ folder`)
      continue
    }
    const file = path.join(path.dirname(feed), entry.url)
    if (!fs.existsSync(file)) failures.push(`${entry.url} is missing next to the feed`)
    else {
      if (sha512(file) !== entry.sha512) failures.push(`${entry.url}: sha512 does not match`)
      if (String(fs.statSync(file).size) !== entry.size) failures.push(`${entry.url}: size does not match`)
    }
  }
  if (entries.length && top('path') !== entries[0].url) failures.push('path is not the first file')
  if (entries.length && top('sha512') !== entries[0].sha512) failures.push('sha512 is not the first file\'s')
  if (failures.length) {
    console.error('Feed check failed:\n  - ' + failures.join('\n  - '))
    process.exit(1)
  }
  console.log(`Feed ok: ${path.basename(feed)}, version ${version}, ${entries.length} file(s)`)
  process.exit(0)
}

const version = option('version')
const out = option('out')
const installer = option('installer')
const mac = option('mac')
const linux = option('linux')
if ([installer, mac, linux].filter(Boolean).length !== 1 || !version || !out) {
  throw new Error('Usage: (--installer <Jubbio-Setup.exe> | --mac <folder> | --linux <folder>) --version <x.y.z> --out <folder>   |   --check <latest*.yml>')
}
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`Not a release version: ${version}`)

// What goes into the feed: the file names (the first one is the one `path` names) and the feed's own name.
let sourceDir
let names
let feedName
if (installer) {
  sourceDir = path.dirname(path.resolve(installer))
  names = [path.basename(installer)]
  feedName = 'latest.yml'
  if (names[0] !== 'Jubbio-Setup.exe') throw new Error(`The installer must be called Jubbio-Setup.exe, not ${names[0]}`)
} else if (mac) {
  sourceDir = path.resolve(mac)
  // Update archives first (the updater uses the .zip), installers after them, as electron-builder lists them.
  names = ['zip', 'dmg'].flatMap(extension => ['arm64', 'x64'].map(arch => `Jubbio-${arch}.${extension}`))
  feedName = 'latest-mac.yml'
} else {
  sourceDir = path.resolve(linux)
  names = ['Jubbio.AppImage']
  feedName = 'latest-linux.yml'
}

const folder = path.resolve(out)
const versionDir = `v${version}`
fs.mkdirSync(path.join(folder, versionDir), { recursive: true })
const files = names.map(name => {
  const source = path.join(sourceDir, name)
  if (!fs.existsSync(source)) throw new Error(`missing ${name} in ${sourceDir}`)
  fs.copyFileSync(source, path.join(folder, versionDir, name))
  return { url: `${versionDir}/${name}`, sha512: sha512(source), size: fs.statSync(source).size }
})

const lines = [`version: ${version}`, 'files:']
for (const file of files) lines.push(`  - url: ${file.url}`, `    sha512: ${file.sha512}`, `    size: ${file.size}`)
lines.push(`path: ${files[0].url}`, `sha512: ${files[0].sha512}`, `releaseDate: '${new Date().toISOString()}'`, '')
fs.writeFileSync(path.join(folder, feedName), lines.join('\n'))
console.log(`wrote ${files.length} file(s) to ${path.join(folder, versionDir)} and ${feedName}`)
console.log(`Upload ${versionDir}/ to https://cdn.jubbio.com/downloads/${versionDir}/ first, ${feedName} to https://cdn.jubbio.com/downloads/ last.`)
