// Export the desktop project and its shared web resources into a fresh directory.
const fs = require('node:fs')
const path = require('node:path')
const { execFileSync } = require('node:child_process')

const monorepo = path.resolve(__dirname, '../..')
const native = path.join(monorepo, 'jubbio-gpui')
const output = process.argv[2] && path.resolve(process.argv[2])
if (!output || fs.existsSync(output)) {
  throw new Error('Usage: node tools/export-desktop.cjs <new-output-directory>')
}

const tracked = execFileSync('git', ['ls-files', '--cached', '-z', '--', 'jubbio-gpui/'], {
  cwd: monorepo,
  encoding: 'utf8',
  maxBuffer: 16 * 1024 * 1024,
}).split('\0').filter(Boolean).map(file => file.slice('jubbio-gpui/'.length))
  .filter(file => file.includes('/') || !/^(AYARLAR_|PARITY_|PERFORMANS_|REST_KULLANIMI_|GUVENLIK_)/.test(file))

const files = new Set([...tracked,
  '.github/workflows/release.yml',
  '.github/workflows/release-windows.yml',
  '.github/workflows/release-macos.yml',
  '.github/workflows/release-linux.yml',
  'packaging/linux/jubbio.desktop',
  'packaging/linux/jubbio.png',
  'packaging/linux/jubbio.spec',
  'tools/linux/build-appimage.sh',
  'tools/linux/build-packages.sh',
  'tools/linux/feed.cjs',
  '.gitattributes',
  '.gitignore',
  'src/updater/update_key.pub',
  'packaging/windows/installer.nsi',
  'packaging/windows/version.rs',
  'tools/windows/prepare-webrtc.ps1',
  'src/legacy_session.rs',
  'src/os/global_hook/macos.rs',
  'tools/electron-bridge-feed.cjs',
  'tools/export-desktop.cjs',
  'tools/social/assets.rs',
  'tools/social/bench.js',
  'src/voice/capture/gpu.rs',
  'src/voice/capture/gpu_budget.rs',
  'src/voice/capture/gpu_share.cpp',
  'src/voice/capture/gpu_video.h',
  'src/voice/desktop_audio/feedback.rs',
  'src/voice/engine/desktop_budget.rs',
  'src/voice/engine/gpu_share_test.rs',
  'src/voice/engine/media_loopback.rs',
  'src/voice/engine/network_loopback.rs',
  'src/voice/engine/playout.rs',
  'src/voice/engine/screen_client.rs',
  'src/voice/engine/screen_repair.rs',
  'src/voice/engine/share_process.rs',
  'src/voice/engine/share_process/preview.rs',
  'src/voice/engine/share_process/unix.rs',
  'tools/gpu-share/loopback.ps1',
  'tools/gpu-share/speech_quality.py',
  'src/voice/social.rs',
  'src/voice/social/host.rs',
  'src/voice/social/webkit.rs',
  'tools/social/webkit.ts',
  'src/voice/social/projection.rs',
  'src/voice/social/probe.rs',
  'tools/social/projection-test.js',
  'src/voice/social/i420.rs',
  'src/voice/social/requests.rs',
  'tools/release-version.cjs',
  'tools/update-sign.cjs',
  'updater/Cargo.lock',
])
for (const file of files) {
  if (/\.(pem|p12|pfx|key)$/i.test(file) || /(^|\/)(\.env(?:\.|\/|$)|credentials\.json$)/i.test(file)) {
    throw new Error(`Refusing to export a credential path: ${file}`)
  }
}

fs.mkdirSync(output)
for (const file of files) {
  const source = path.join(native, file)
  if (!fs.existsSync(source) || !fs.lstatSync(source).isFile()) continue
  const destination = path.join(output, file)
  fs.mkdirSync(path.dirname(destination), { recursive: true })
  fs.copyFileSync(source, destination, fs.constants.COPYFILE_EXCL)
  fs.chmodSync(destination, fs.statSync(source).mode & 0o777)
}
fs.cpSync(path.join(monorepo, 'src/i18n/locales'), path.join(output, 'shared/i18n/locales'), { recursive: true })
fs.cpSync(path.join(monorepo, 'src/data/stickers'), path.join(output, 'shared/data/stickers'), { recursive: true })
fs.mkdirSync(path.join(output, 'shared/data/legal'), { recursive: true })
for (const name of ['terms-of-service.json', 'privacy-policy.json']) {
  fs.copyFileSync(path.join(monorepo, 'src/data/legal', name), path.join(output, 'shared/data/legal', name))
}
execFileSync(process.execPath, [path.join(native, 'tools/social/build.mjs'), path.join(output, 'shared/social')], { stdio: 'inherit' })
console.log(`Exported desktop source to ${output}`)
