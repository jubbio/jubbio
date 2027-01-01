'use strict'
// Synthetic Debian/Arch archives only. No client, downloader or installer runs.
const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const os = require('node:os')
const crypto = require('node:crypto')
const { gzipSync } = require('node:zlib')
const { generate, readVersion, releaseAsset } = require('./prepare.cjs')
const project = path.resolve(__dirname, '../..')
const version = readVersion()
const sha = bytes => crypto.createHash('sha256').update(bytes).digest('hex')
const source = 'jubbio-' + version + '-x86_64.deb'
const read = name => fs.readFileSync(path.join(project, name))

function elf() {
  const data = Buffer.alloc(224)
  const interp = '/lib64/ld-linux-x86-64.so.2\0'
  data.set([127, 69, 76, 70, 2, 1, 1])
  data.writeUInt16LE(3, 16)
  data.writeUInt16LE(62, 18)
  data.writeUInt32LE(1, 20)
  data.writeBigUInt64LE(64n, 32)
  data.writeUInt16LE(64, 52)
  data.writeUInt16LE(56, 54)
  data.writeUInt16LE(2, 56)
  data.writeUInt32LE(1, 64)
  data.writeUInt32LE(5, 68)
  data.writeBigUInt64LE(BigInt(data.length), 96)
  data.writeUInt32LE(3, 120)
  data.writeBigUInt64LE(176n, 128)
  data.writeBigUInt64LE(BigInt(interp.length), 152)
  data.write(interp, 176)
  return data
}

function tar(entries) {
  const blocks = []
  for (const [name, value, type = '0', mode = 0o644] of entries) {
    const data = Buffer.from(value)
    const header = Buffer.alloc(512)
    header.write(name)
    header.write(mode.toString(8).padStart(7, '0'), 100)
    header.write('0000000\0'.repeat(2), 108)
    header.write(data.length.toString(8).padStart(11, '0'), 124)
    header.write('00000000000', 136)
    header.fill(32, 148, 156)
    header.write(type, 156)
    if (type === '2') header.write('../outside', 157)
    header.write('ustar\0' + '00', 257)
    const checksum = header.reduce((a, b) => a + b, 0)
    header.write(checksum.toString(8).padStart(6, '0') + '\0 ', 148)
    blocks.push(header, data, Buffer.alloc((512 - data.length % 512) % 512))
  }
  return gzipSync(Buffer.concat([...blocks, Buffer.alloc(1024)]))
}

function ar(name, bytes) {
  const meta = (name + '/').padEnd(16) + '0'.padEnd(12) + '0'.padEnd(6).repeat(2) +
    '100644'.padEnd(8) + String(bytes.length).padEnd(10) + String.fromCharCode(96) + '\n'
  assert.equal(meta.length, 60)
  return Buffer.concat([Buffer.from(meta), bytes, Buffer.alloc(bytes.length % 2, 10)])
}

function payload() {
  return [
    ['./usr/bin/Jubbio', elf(), '0', 0o755],
    ['./usr/share/applications/jubbio.desktop', read('packaging/linux/jubbio.desktop')],
    ['./usr/share/icons/hicolor/256x256/apps/jubbio.png', read('packaging/linux/jubbio.png')],
    ['./usr/share/doc/jubbio/LICENSE', read('LICENSE')],
    ['./usr/share/doc/jubbio/THIRD_PARTY_NOTICES.md', read('THIRD_PARTY_NOTICES.md')],
  ]
}

function fixture(t, modify = () => {}, v = version, arch = 'amd64') {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'jubbio aur test-'))
  t.after(() => {
    assert.equal(path.dirname(root), path.resolve(os.tmpdir()))
    assert.match(path.basename(root), /^jubbio aur test-[a-zA-Z0-9]+$/)
    fs.rmSync(root, { recursive: true, force: true })
  })
  const files = payload()
  modify(files)
  const deb = path.join(root, 'test fixture.deb'), out = path.join(root, 'recipe')
  const control = 'Package: jubbio\nVersion: ' + v + '\nArchitecture: ' + arch + '\n'
  const archive = Buffer.concat([
    Buffer.from('!<arch>\n'), ar('debian-binary', Buffer.from('2.0\n')),
    ar('control.tar.gz', tar([['./control', control]])), ar('data.tar.gz', tar(files)),
  ])
  fs.writeFileSync(deb, archive)
  const digest = sha(archive)
  const args = ['--deb', deb, '--sha256', digest]
  return { root, out, deb, args, digest, size: archive.length, create: () => generate([...args, '--out', out]) }
}

function metadata(size, digest) {
  return {
    tag_name: 'v' + version, draft: false, prerelease: false,
    assets: [{ name: 'Jubbio.deb', state: 'uploaded', size, digest: 'sha256:' + digest,
      browser_download_url: 'https://github.com/jubbio/jubbio/releases/download/v' + version + '/Jubbio.deb' }],
  }
}

test('local recipe verifies the DEB, stages five files and resolves matching metadata', t => {
  const { out, create, digest } = fixture(t)
  create()
  assert.deepEqual(fs.readdirSync(out).sort(), ['.SRCINFO', 'PKGBUILD', source])
  const pkg = fs.readFileSync(path.join(out, 'PKGBUILD'), 'utf8')
  const info = fs.readFileSync(path.join(out, '.SRCINFO'), 'utf8')
  assert.ok(pkg.includes("source=('" + source + "')"))
  for (const value of ['pkgver = ' + version, 'source = ' + source, 'noextract = ' + source,
    'sha256sums = ' + digest, 'depends = gtk3', 'provides = jubbio=' + version, 'options = !strip']) {
    assert.ok(info.includes('\t' + value + '\n'), value)
  }
  assert.equal(sha(fs.readFileSync(path.join(out, source))), digest)
  assert.doesNotMatch(pkg + info, /@[A-Z_]+@|SKIP/)
  assert.throws(create, /new output/)
})

test('tagged release mode produces only the two recipe files and detects stale metadata', t => {
  const { root, out, args, size, digest } = fixture(t)
  const file = path.join(root, 'release.json')
  const release = metadata(size, digest)
  fs.writeFileSync(file, JSON.stringify(release))
  const inputs = [...args, '--metadata', file, '--pkgrel', '2']
  generate([...inputs, '--out', out])
  assert.deepEqual(fs.readdirSync(out).sort(), ['.SRCINFO', 'PKGBUILD'])
  const info = path.join(out, '.SRCINFO')
  const body = fs.readFileSync(info, 'utf8')
  assert.ok(body.includes('source = ' + source + '::' + release.assets[0].browser_download_url))
  assert.ok(body.includes('pkgrel = 2'))
  generate([...inputs, '--check', out])
  fs.writeFileSync(info, body.replace('pkgrel = 2', 'pkgrel = 1'))
  assert.throws(() => generate([...inputs, '--check', out]), /Stale .SRCINFO/)
})

test('no unverified source, checksum mismatch or shell input can emit a recipe', t => {
  const { root, deb, args, out, size, digest, create } = fixture(t)
  const output = ['--out', out]
  assert.throws(() => generate(['--deb', deb, ...output]), /Expected --deb/)
  assert.throws(() => generate([...args, '--pkgrel', '1; exit', ...output]), /Invalid pkgrel/)
  const file = path.join(root, 'release.json')
  const release = metadata(size, digest)
  release.assets[0].digest = 'sha256:' + '0'.repeat(64)
  fs.writeFileSync(file, JSON.stringify(release))
  assert.throws(() => generate([...args, '--metadata', file, ...output]), /conflicting SHA-256/)
  fs.appendFileSync(deb, 'test mismatch')
  assert.throws(create, /SHA-256 mismatch/)
  assert.ok(!fs.existsSync(out))
  assert.ok(!fs.readdirSync(root).some(name => name.startsWith('.jubbio-aur-')))
})

test('metadata must describe one stable, uploaded asset with exact URL, size, tag and digest', () => {
  const release = () => metadata(123, '0'.repeat(64))
  for (const item of [{ tag_name: 'v0.0.0' }, { draft: true }, { prerelease: true }, { assets: [] },
    { assets: [...release().assets, ...release().assets] }]) {
    assert.throws(() => releaseAsset({ ...release(), ...item }, version, 123))
  }
  for (const change of [{ name: 'other.deb' }, { size: 122 }, { browser_download_url: 'file:///tmp/archive' },
    { state: 'pending' }, { digest: null }]) {
    const candidate = release()
    Object.assign(candidate.assets[0], change)
    assert.throws(() => releaseAsset(candidate, version, 123))
  }
})

test('post-build package checks identical payload, modes, metadata and absence of install hooks', t => {
  const { args, out, root, create } = fixture(t)
  const file = path.join(root, 'synthetic.pkg.tar.gz')
  create()
  const info = 'pkgname = jubbio-bin\npkgver = ' + version + '-1\narch = x86_64\nlicense = AGPL-3.0-only\n'
  const entries = [
    ['.PKGINFO', info], ['.BUILDINFO', 'synthetic'], ['.MTREE', 'synthetic'],
    ...payload().map(([name, ...rest]) => [
      name.slice(2).replace('doc/jubbio/LICENSE', 'licenses/jubbio-bin/LICENSE')
        .replace('doc/jubbio/', 'doc/jubbio-bin/'), ...rest,
    ]),
  ]
  const verify = data => {
    fs.writeFileSync(file, tar(data))
    generate([...args, '--check', out, '--package', file])
  }
  verify(entries)
  assert.throws(() => verify([...entries, ['.INSTALL', 'not executed']]), /Unexpected Arch package files/)
  entries[3][1][200]++
  assert.throws(() => verify(entries), /Arch package contents differ: usr\/bin\/Jubbio/)
})

for (const [description, mutate, v, arch, error] of [
  ['wrong version', undefined, '0.0.0', 'amd64', /does not match/],
  ['wrong Debian architecture', undefined, version, 'arm64', /does not match/],
  ['non-x86 executable', files => files[0][1].writeUInt16LE(183, 18), version, 'amd64', /x86-64 executable/],
  ['truncated ELF', files => { files[0][1] = elf().subarray(0, 90) }, version, 'amd64', /Truncated ELF/],
  ['unexpected interpreter', files => files[0][1].write('/evil/', 176), version, 'amd64', /dynamically linked/],
  ['symlink', files => files.push(['./usr/link', '', '2']), version, 'amd64', /link or special/],
  ['duplicate file', files => files.push(files[0]), version, 'amd64', /duplicate file/],
  ['missing license', files => files.splice(3, 1), version, 'amd64', /Missing/],
  ['modified launcher', files => { files[1][1] = 'Exec=wrong\n' }, version, 'amd64', /differs from this checkout/],
]) {
  test('rejects ' + description, t => {
    const { create, out } = fixture(t, mutate, v, arch)
    assert.throws(create, error)
    assert.ok(!fs.existsSync(out))
  })
}
