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
  'tools/character-files.cjs',
  'tools/watch-together.test.mjs',
  // Locally added native modules must be available in a fresh standalone
  // build before they have been staged. Keep the supplement explicit.
  'src/auth/qr.rs',
  'src/chat/character_emoji.rs',
  'src/device_alerts.rs',
  'src/user_settings/app_icon.rs',
  'src/voice/desktop_audio/virtual_source.rs',
  'src/voice/dm_social.rs',
  'src/voice/dm_social/policy.rs',
  'src/voice/share_sound.rs',
  'src/voice/roster_order.rs',
  'src/voice/suggestions_voice.rs',
  'src/shared_guild_actions/game-integration.test.cjs',
  'src/voice/capture/pen_overlay.cpp',
  'src/voice/engine/drawing.rs',
  'src/voice/panel/screen_pen.rs',
  'src/voice/pen.rs',
  'src/voice/pen_overlay.rs',
  'src/activity/processes/unix.rs',
  ...['.SRCINFO.in', '.gitattributes', 'PKGBUILD.in', 'README.md', 'preflight.sh', 'prepare.cjs', 'prepare.test.cjs']
    .map(file => 'packaging/aur/' + file),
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
const desktopModules = {
  'src': ['account_suggestions', 'developer_actions', 'guild_admin_tools', 'guild_community', 'guild_suggestions', 'profile_suggestions', 'shared_guild_actions'],
  'src/developer_actions': ['model', 'model_tests', 'view'],
  'src/account_suggestions': ['family', 'identity', 'model', 'model_tests', 'rewards', 'year'],
  'src/chat/conversation_tools': ['group', 'mod', 'model', 'private_photo', 'viewer'],
  'src/chat/message_tools': ['discussion', 'media', 'media_policy', 'mod', 'model', 'reading'],
  'src/chat/suggestions': ['mod', 'pictures', 'policy', 'poll_wire', 'polls', 'search', 'timed'],
  'src/guild_admin_tools': ['display', 'grant', 'model', 'model_tests', 'options'],
  'src/guild_community': ['appeals', 'entry', 'feed', 'model', 'quiz', 'rewards', 'tests'],
  'src/guild_community/entry': ['visibility'],
  'src/guild_suggestions': ['events', 'model', 'model_tests', 'preview'],
  'src/navigation/message/tests': ['suggestions', 'suggestions_chat', 'suggestions_desktop', 'suggestions_developer', 'suggestions_guilds', 'suggestions_profile'],
  'src/os': ['app_icon'],
  'src/os/app_icon': ['art', 'tests', 'windows'],
  'src/overlay': ['direct_messages'],
  'src/overlay/direct_messages': ['desktop', 'policy'],
  'src/profile_suggestions': ['accounts', 'bio', 'cards', 'editor', 'history', 'model', 'model_tests'],
  'src/shared_guild_actions': ['board', 'choices', 'model', 'model_tests'],
}
for (const [folder, names] of Object.entries(desktopModules)) {
  for (const name of names) files.add(folder + '/' + name + '.rs')
}
// Cargo resolves the local GLib patch even when preparing the package on Windows.
// Include only crate sources, tests and notices in a working-tree export.
for (const file of ['Cargo.toml', 'Cargo.toml.orig', 'COPYRIGHT', 'LICENSE', 'README.md', 'JUBBIO-PATCH.md', 'Gir.toml', 'Gir_GObject.toml', 'src/auto/versions.txt']) {
  files.add('vendor/glib/' + file)
}
function addGlibSource(folder) {
  for (const entry of fs.readdirSync(path.join(native, folder), { withFileTypes: true })) {
    const relative = folder + '/' + entry.name
    if (entry.isDirectory()) addGlibSource(relative)
    else if (entry.isFile() && /\.(?:rs|stderr)$/.test(entry.name)) files.add(relative)
  }
}
for (const folder of ['src', 'tests', 'benches']) addGlibSource('vendor/glib/' + folder)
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
const characters = require('./character-files.cjs')
fs.mkdirSync(path.join(output, 'shared/assets/characters'), { recursive: true })
for (const file of characters) {
  fs.copyFileSync(path.join(monorepo, 'src/assets/characters', file), path.join(output, 'shared/assets/characters', file))
}
fs.mkdirSync(path.join(output, 'shared/data/legal'), { recursive: true })
for (const name of ['terms-of-service.json', 'privacy-policy.json']) {
  fs.copyFileSync(path.join(monorepo, 'src/data/legal', name), path.join(output, 'shared/data/legal', name))
}
execFileSync(process.execPath, [path.join(native, 'tools/social/build.mjs'), path.join(output, 'shared/social')], { stdio: 'inherit' })
console.log(`Exported desktop source to ${output}`)
