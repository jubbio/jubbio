// Checks a macOS release folder the way scripts/verify-mac-release.mjs checks the Electron one: both architectures have their
// installer and update archive, the manifest lists them, and (on macOS) each executable has the right architecture and the
// apps are signed, notarized and stapled.
//
//   node tools/macos/verify.cjs [dir]
//   MACOS_SIGN=0 skips the signature checks (a dry-run build)
const fs = require('fs')
const path = require('path')
const { execFileSync } = require('child_process')

function verifyRelease(dir) {
  const manifest = fs.readFileSync(path.join(dir, 'latest-mac.yml'), 'utf8')
  const entries = new Set([...manifest.matchAll(/^\s*-\s*url:\s*(.+)$/gm)].map(match => path.posix.basename(match[1].trim().replace(/^['"]|['"]$/g, ''))))
  for (const arch of ['arm64', 'x64']) {
    for (const extension of ['dmg', 'zip']) {
      const name = `Jubbio-${arch}.${extension}`
      if (!entries.has(name) || !fs.existsSync(path.join(dir, name))) throw Error(`Missing macOS ${arch} artifact/manifest entry: ${name}`)
    }
  }
  if (!/^version:\s*\S+/m.test(manifest)) throw Error('latest-mac.yml has no version')
}

function verifyBinaries(dir, run = execFileSync) {
  const sign = process.env.MACOS_SIGN !== '0'
  for (const [folder, arch] of [['mac-arm64', 'arm64'], ['mac', 'x86_64']]) {
    const app = path.join(dir, folder, 'Jubbio.app')
    // -verify_arch consumes every following argument as an architecture.
    run('lipo', [path.join(app, 'Contents/MacOS/Jubbio'), '-verify_arch', arch], { stdio: 'inherit' })
    if (!sign) continue
    run('codesign', ['--verify', '--deep', '--strict', '--verbose=2', app], { stdio: 'inherit' })
    run('xcrun', ['stapler', 'validate', app], { stdio: 'inherit' })
    run('spctl', ['--assess', '--type', 'execute', '--verbose', app], { stdio: 'inherit' })
  }
}

if (require.main === module) {
  const dir = path.resolve(process.argv[2] || 'release')
  verifyRelease(dir)
  if (process.platform === 'darwin') verifyBinaries(dir)
  console.log('Verified Apple Silicon + Intel installers, update archives and the manifest')
}
module.exports = { verifyRelease, verifyBinaries }
