// Builds the update folder the client reads, and can serve it for a local test.
//
//   node tools/update-feed.cjs --exe target/release/Jubbio.exe --version 0.2.0 --out release/native
//   node tools/update-feed.cjs --out release/native --serve 8080      (then: JUBBIO_UPDATE_URL=http://localhost:8080)
//
// Writes <out>/Jubbio-<version>.exe and <out>/latest.yml (electron-builder's format: version, files with sha512 in base64
// and size). Sign latest.yml (tools/update-sign.cjs) and attach the folder's files to the GitHub release of the tag
// (.github/workflows/release-windows.yml does all of it).
const fs = require('fs')
const path = require('path')
const crypto = require('crypto')
const http = require('http')

const args = process.argv.slice(2)
const option = name => {
  const index = args.indexOf(`--${name}`)
  return index >= 0 ? args[index + 1] : undefined
}
const out = path.resolve(option('out') || 'release/native')

if (option('exe')) {
  const version = option('version')
  if (!version) throw new Error('--version is required with --exe')
  const source = path.resolve(option('exe'))
  const name = `Jubbio-${version}.exe`
  fs.mkdirSync(out, { recursive: true })
  fs.copyFileSync(source, path.join(out, name))
  const bytes = fs.readFileSync(source)
  const sha512 = crypto.createHash('sha512').update(bytes).digest('base64')
  const yml = [
    `version: ${version}`,
    'files:',
    `  - url: ${name}`,
    `    sha512: ${sha512}`,
    `    size: ${bytes.length}`,
    `path: ${name}`,
    `sha512: ${sha512}`,
    `releaseDate: '${new Date().toISOString()}'`,
    '',
  ].join('\n')
  fs.writeFileSync(path.join(out, 'latest.yml'), yml)
  console.log(`wrote ${path.join(out, name)} (${bytes.length} bytes) and latest.yml`)
}

if (option('serve')) {
  const port = Number(option('serve'))
  http
    .createServer((request, response) => {
      const file = path.join(out, decodeURIComponent(request.url.split('?')[0]))
      if (!file.startsWith(out) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
        response.writeHead(404).end()
        console.log('404', request.url)
        return
      }
      console.log('200', request.url)
      response.writeHead(200, { 'content-length': fs.statSync(file).size })
      fs.createReadStream(file).pipe(response)
    })
    .listen(port, () => console.log(`serving ${out} on http://localhost:${port}`))
}
