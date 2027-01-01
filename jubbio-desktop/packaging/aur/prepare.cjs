#!/usr/bin/env node
'use strict'
// Offline only. No release lookup, download, signing, installation or upload.
const fs = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')
const { execFileSync } = require('node:child_process')
const project = path.resolve(__dirname, '../..')
const text = file => fs.readFileSync(file, 'utf8').replaceAll('\r\n', '\n')
const requireThat = (ok, message) => { if (!ok) throw Error(message) }

function readVersion() {
  const manifest = text(path.join(project, 'Cargo.toml')).split(/\n\[/)[0]
  const version = manifest.match(/^version\s*=\s*"(\d+\.\d+\.\d+)"\s*$/m)?.[1]
  requireThat(version && /^name\s*=\s*"jubbio-gpui"\s*$/m.test(manifest), 'Invalid desktop Cargo.toml')
  const lock = text(path.join(project, 'Cargo.lock'))
  requireThat(lock.includes('[[package]]\nname = "jubbio-gpui"\nversion = "' + version + '"\n'), 'Cargo.lock version mismatch')
  if (process.env.GITHUB_REF_TYPE === 'tag') {
    requireThat(process.env.GITHUB_REF_NAME === 'v' + version, 'Release tag differs from Cargo.toml')
  }
  return version
}

function releaseAsset(metadata, version, size) {
  const tag = 'v' + version
  const base = text(path.join(project, 'src/updater/feed.rs')).match(/^const TAG_BASE: &str = "([^"]+)";/m)?.[1]
  requireThat(base === 'https://github.com/jubbio/jubbio/releases/download', 'Review the desktop release origin')
  const canonical = base + '/' + tag + '/Jubbio.deb'
  requireThat(metadata?.tag_name === tag && metadata.draft === false && metadata.prerelease === false,
    'Expected a published stable release of ' + tag)
  const matches = metadata.assets?.filter(a => a?.name === 'Jubbio.deb')
  requireThat(matches?.length === 1 && matches[0].state === 'uploaded', 'Expected one released Jubbio.deb asset')
  const [asset] = matches
  requireThat(asset.browser_download_url === canonical && asset.size === size, 'Release asset URL or size mismatch')
  requireThat(/^sha256:[a-f0-9]{64}$/.test(asset.digest), 'Missing release asset SHA-256')
  return { url: canonical, sha256: asset.digest.slice(7) }
}

function hash(file) {
  const fd = fs.openSync(file, 'r')
  const bytes = Buffer.alloc(1024 * 1024)
  const digest = crypto.createHash('sha256')
  try {
    let count
    while ((count = fs.readSync(fd, bytes, 0, bytes.length, null))) digest.update(bytes.subarray(0, count))
    return digest.digest('hex')
  } finally { fs.closeSync(fd) }
}

function verifyStage(staged) {
  const references = {
    'usr/share/applications/jubbio.desktop': 'packaging/linux/jubbio.desktop',
    'usr/share/icons/hicolor/256x256/apps/jubbio.png': 'packaging/linux/jubbio.png',
    'usr/share/licenses/jubbio-bin/LICENSE': 'LICENSE',
    'usr/share/doc/jubbio-bin/THIRD_PARTY_NOTICES.md': 'THIRD_PARTY_NOTICES.md',
  }
  for (const [target, reference] of Object.entries(references)) {
    const expected = path.join(project, reference)
    const actual = path.join(staged, target)
    requireThat(fs.lstatSync(actual).isFile(), 'Missing regular file: ' + target)
    const matches = reference.endsWith('.png') ? hash(actual) === hash(expected) : text(actual) === text(expected)
    requireThat(matches, 'Release differs from this checkout: ' + reference)
  }
  const desktop = text(path.join(staged, 'usr/share/applications/jubbio.desktop'))
  for (const field of ['Exec=Jubbio %U', 'Icon=jubbio', 'MimeType=x-scheme-handler/jubbio;']) {
    requireThat(desktop.split('\n').includes(field), 'Review desktop launcher: ' + field)
  }
  const file = path.join(staged, 'usr/bin/Jubbio')
  const info = fs.lstatSync(file)
  requireThat(info.isFile() && info.size >= 64, 'Invalid ELF size')
  if (process.platform === 'linux') requireThat((info.mode & 0o777) === 0o755, 'Missing executable mode')
  // Check the program header table and native ELF interpreter without using ldd
  // or executing the input. Reject truncated binaries and shared objects.
  const fd = fs.openSync(file, 'r')
  const read = (position, length) => {
    requireThat(position >= 0 && position + length <= info.size, 'Truncated ELF')
    const bytes = Buffer.alloc(length)
    requireThat(fs.readSync(fd, bytes, 0, length, position) === length, 'Incomplete ELF')
    return bytes
  }
  try {
    const header = read(0, 64)
    const offset = Number(header.readBigUInt64LE(32)), count = header.readUInt16LE(56)
    requireThat(header.readUInt32LE(20) === 1 && header.readUInt16LE(52) === 64 &&
      header.readUInt16LE(54) === 56 && count > 0 && count < 256 && offset >= 64, 'Invalid ELF program table')
    const table = read(offset, count * 56)
    let executable = false, interpreter
    for (let i = 0; i < count; i++) {
      const line = table.subarray(56 * i)
      const type = line.readUInt32LE(0), flags = line.readUInt32LE(4)
      const start = Number(line.readBigUInt64LE(8)), size = Number(line.readBigUInt64LE(32))
      requireThat(start + size <= info.size, 'Truncated ELF segment')
      if (type === 1 && size > 0 && (flags & 1)) executable = true
      if (type === 3) {
        requireThat(!interpreter && size > 0 && size <= 128, 'Invalid ELF interpreter')
        interpreter = read(start, size).toString('utf8')
      }
    }
    requireThat(executable && interpreter === '/lib64/ld-linux-x86-64.so.2\0', 'Expected a dynamically linked x86-64 Linux binary')
  } finally { fs.closeSync(fd) }
}

function render(template, fields) {
  return text(path.join(__dirname, template)).replace(/@([A-Z0-9_]+)@/g, (_, key) => {
    requireThat(Object.hasOwn(fields, key), 'Unexpected template field ' + key)
    return fields[key]
  })
}

function parseArgs(argv) {
  const options = {}
  while (argv.length) {
    const key = argv.shift(), value = argv.shift()
    requireThat(['--out', '--deb', '--sha256', '--metadata', '--pkgrel', '--check', '--package'].includes(key)
      && !Object.hasOwn(options, key.slice(2)) && value && !value.startsWith('--'), 'Invalid or repeated argument: ' + key)
    options[key.slice(2)] = value
  }
  requireThat(options.deb && (options.metadata || options.sha256) && !!options.check !== !!options.out,
    'Expected --deb FILE (--sha256 HEX | --metadata RELEASE.json) (--out NEW_DIR | --check DIR [--package ARCHIVE]) [--pkgrel N]')
  requireThat(!options.package || options.check, 'Use --package with --check')
  requireThat(/^[1-9]\d{0,5}$/.test(options.pkgrel ?? '1'), 'Invalid pkgrel')
  return options
}

const normalize = body => body.split('\n').map(s => s.trim()).filter(Boolean).sort().join('\n')
function generate(args) {
  const { out, check, deb, metadata, sha256, pkgrel = '1', package: built } = parseArgs(args)
  const version = readVersion()
  const dest = path.resolve(out || check)
  const parent = path.dirname(dest)
  requireThat(out ? !fs.existsSync(dest) : fs.lstatSync(dest).isDirectory(), 'Use a new output directory or --check an existing one')
  requireThat(fs.lstatSync(deb).isFile(), 'Expected a regular local Debian archive')
  const size = fs.statSync(deb).size
  requireThat(size > 0 && size < 1024 ** 3, 'Unexpected Debian archive size')
  const asset = metadata ? releaseAsset(JSON.parse(text(metadata)), version, size) : null
  const expected = sha256 || asset.sha256
  requireThat(/^[a-f0-9]{64}$/.test(expected) && (!asset || expected === asset.sha256), 'Invalid or conflicting SHA-256')
  const filename = 'jubbio-' + version + '-x86_64.deb'
  const fields = { VERSION: version, PKGREL: pkgrel, SOURCE: asset ? filename + '::' + asset.url : filename, SHA256: expected }
  const temp = fs.mkdtempSync(path.join(parent, '.jubbio-aur-'))
  try {
    const input = path.join(temp, filename)
    fs.copyFileSync(deb, input, fs.constants.COPYFILE_EXCL)
    requireThat(hash(input) === expected, 'Debian archive SHA-256 mismatch')
    if (built) {
      requireThat(fs.lstatSync(built).isFile(), 'Expected a regular Arch package')
      fs.copyFileSync(built, path.join(temp, 'built.pkg.tar'), fs.constants.COPYFILE_EXCL)
    }
    const files = { PKGBUILD: render('PKGBUILD.in', fields) }
    fs.writeFileSync(path.join(temp, 'PKGBUILD'), files.PKGBUILD, { flag: 'wx' })
    const bash = process.platform === 'win32' ? path.join(process.env.ProgramFiles, 'Git/bin/bash.exe') : '/usr/bin/bash'
    const env = { ...process.env, LC_ALL: 'C' }
    for (const name of ['BASH_ENV', 'ENV', 'CDPATH', 'TAR_OPTIONS']) delete env[name]
    const run = { cwd: temp, env, windowsHide: true, encoding: 'utf8' }
    execFileSync(bash, ['--noprofile', '--norc', path.join(__dirname, 'preflight.sh')], run)
    verifyStage(path.join(temp, 'staged'))
    const actual = text(path.join(temp, 'fields'))
    fields.DEPENDENCIES = actual.split('\n').filter(line => /^\t(checkdepends|makedepends|depends|optdepends) = /.test(line)).join('\n')
    const preview = render('.SRCINFO.in', fields)
    requireThat(normalize(preview) === normalize(actual), 'PKGBUILD and .SRCINFO template differ')
    const arch = process.platform === 'linux' && fs.existsSync('/usr/bin/makepkg')
    files['.SRCINFO'] = arch ? execFileSync('/usr/bin/makepkg', ['--printsrcinfo'], run) : preview
    requireThat(normalize(files['.SRCINFO']) === normalize(actual), 'makepkg generated different package fields')
    if (check) {
      for (const [name, body] of Object.entries(files)) {
        const existing = text(path.join(dest, name))
        requireThat(name === 'PKGBUILD' ? existing === body : normalize(existing) === normalize(body), 'Stale ' + name)
      }
      if (!asset) requireThat(hash(path.join(dest, filename)) === expected, 'Stale local archive')
    } else {
      const staging = path.join(temp, 'out')
      fs.mkdirSync(staging)
      for (const [name, body] of Object.entries(files)) fs.writeFileSync(path.join(staging, name), body, { flag: 'wx' })
      if (!asset) fs.renameSync(input, path.join(staging, filename))
      fs.renameSync(staging, dest)
    }
    console.log('jubbio-bin ' + version + '-' + pkgrel, asset ? 'tagged release' : 'local archive', check ? 'checked' : 'prepared',
      built ? 'including package contents' : '', arch ? '(makepkg metadata)' : '(preview metadata; verify with makepkg on Arch)')
  } finally {
    if (path.dirname(temp) === parent && path.basename(temp).startsWith('.jubbio-aur-')) fs.rmSync(temp, { recursive: true, force: true })
  }
}

if (require.main === module) {
  try { generate(process.argv.slice(2)) } catch (error) {
    console.error('Jubbio Arch: ' + error.message)
    process.exitCode = 1
  }
}
module.exports = { generate, readVersion, releaseAsset }
