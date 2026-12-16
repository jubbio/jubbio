// A separate entry, sharing the web renderer and wardrobe. No dev server or remote login page.
import { build, normalizePath } from 'vite'
import { productionRooms } from '../../../tools/vite/productionRooms.mjs'
import tailwind from '@tailwindcss/vite'
import { cpSync, mkdirSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { dirname, resolve, relative, isAbsolute } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = dirname(fileURLToPath(import.meta.url))
const repo = resolve(root, '../../..')
const out = resolve(process.argv[2])
const inputs = new Set([resolve(repo, 'tools/vite/productionRooms.mjs')])
const debug = process.argv[4] === '--debug-rooms'
const roomPlugins = () => debug ? [] : [productionRooms()]
const native = new Map([
  ['@livekit/components-react', 'bridge.ts'],
  ['@/components/layout/PersistentVoiceConnection.shared', 'bridge.ts'],
  ['@/stores/voiceStore', 'bridge.ts'],
  ['@/stores/friendsStore', 'bridge.ts'],
  ['@/hooks/useGuildPermissions', 'bridge.ts'],
  ['@/hooks/useChannelPermission', 'bridge.ts'],
  ['@/hooks/useAuthStore', 'bridge.ts'],
  ['@/services/cache/CacheManager', 'bridge.ts'],
  ['@/api/axios', 'bridge.ts'],
  ['@/api/apps', 'tables.ts'],
  ['../voice/watch/events', 'bridge.ts'],
  ['../VoiceChatSidePanel', 'bridge.ts'],
  ['./SpatialVoice', 'spatial.ts'],
  ['./bindScreenVideo', 'screen.ts'],
])
const result = await build({
  root, configFile: false, publicDir: false, envFile: false,
  // The room geometry module worker can emit multiple chunks.
  mode: debug ? 'desktop-debug' : 'production',
  worker: { format: 'es', plugins: roomPlugins },
  esbuild: { jsx: 'automatic' },
  plugins: [...roomPlugins(), {
    name: 'native-social', enforce: 'pre',
    resolveId(id, from) {
      if (native.has(id) && (!id.startsWith('.') || from?.includes('/server/social/'))) {
        return normalizePath(resolve(root, native.get(id)))
      }
    },
    generateBundle() {
      const modules = [...this.getModuleIds()]
      if (modules.filter(id => normalizePath(id) === normalizePath(resolve(root, 'bridge.ts'))).length !== 1) {
        this.error('The native room must use a single IPC bridge')
      }
      if (modules.some(id => /\/layout\/PersistentVoiceConnection(?:\.shared)?\.tsx?$/.test(normalizePath(id)))) {
        this.error('The desktop social room must read the native voice session from bridge.ts')
      }
      for (const path of modules) {
        const file = path.split('?')[0]
        if (isAbsolute(file) && !file.includes('node_modules') && !relative(repo, file).startsWith('..')) inputs.add(file)
      }
    }
  }, tailwind()],
  resolve: { alias: [...[...native].filter(([id]) => id.startsWith('@')).map(([find,file]) => ({ find, replacement: normalizePath(resolve(root,file)) })), { find: /^@\//, replacement: resolve(repo, 'src').replaceAll('\\', '/') + '/' }] },
  build: { target: 'es2022', outDir: out, emptyOutDir: false, reportCompressedSize: false },
})
const assets = result.output.map(entry => entry.fileName)
for (const name of ['avatars', 'rooms', 'assets/jubit-coin.png', 'sounds/rain-loop.mp3', 'sounds/social_enter.wav', 'sounds/social_exit.wav']) {
  const file = resolve(repo, 'public', name)
  mkdirSync(dirname(resolve(out, name)), { recursive: true })
  cpSync(file, resolve(out, name), { recursive: true })
  inputs.add(file)
  if (statSync(file).isDirectory()) {
    for (const item of readdirSync(file, { recursive: true })) {
      if (statSync(resolve(file, item)).isFile()) assets.push(name + '/' + item.replaceAll('\\', '/'))
    }
  } else assets.push(name)
}
writeFileSync(resolve(out, 'assets.txt'), assets.join('\n'))
if (process.argv[3]) writeFileSync(process.argv[3], [...inputs].join('\n'))
