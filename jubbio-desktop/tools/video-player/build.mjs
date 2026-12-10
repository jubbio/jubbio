// Builds `../video-player.html` (one file, script and styles inline) from `entry.jsx` with the
// repository's own esbuild, React and @videojs/react:  node tools/video-player/build.mjs (from the application folder)
import { build } from 'esbuild'
import { readFileSync, writeFileSync, rmSync, mkdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import path from 'node:path'

const here = path.dirname(fileURLToPath(import.meta.url))
const out = path.join(here, '.out')
rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })

await build({
  entryPoints: [path.join(here, 'entry.jsx')],
  bundle: true,
  minify: true,
  format: 'iife',
  outdir: out,
  jsx: 'automatic',
  nodePaths: [path.resolve(here, '../../../node_modules')],
  loader: { '.svg': 'text' },
  define: { 'process.env.NODE_ENV': '"production"' },
  logLevel: 'info',
})

const js = readFileSync(path.join(out, 'entry.js'), 'utf8').replace(/<\/script/gi, '<\\/script')
const css = readFileSync(path.join(out, 'entry.css'), 'utf8')
const html = `<!doctype html>
<html lang="tr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<style>
@font-face{font-family:Inter;src:url(/font/inter) format('truetype');font-weight:100 900}
*,::before,::after{box-sizing:border-box;border:0 solid}
html,body,#root{margin:0;width:100%;height:100%;background:#000;overflow:hidden;font-family:Inter,system-ui,sans-serif;color:#fff}
button{background:none;padding:0;font:inherit;color:inherit;cursor:pointer}
svg,video{display:block}
#boot{position:fixed;inset:0;z-index:5;display:grid;place-items:center;background:#000;pointer-events:none}
#boot i{width:36px;height:36px;border-radius:50%;border:3px solid rgba(255,255,255,.2);border-top-color:#fff;animation:boot-spin .8s linear infinite}
@keyframes boot-spin{to{transform:rotate(360deg)}}
${css}
</style></head><body><div id="root"></div><div id="boot"><i></i></div><script>${js}</script></body></html>`
writeFileSync(path.join(here, '..', 'video-player.html'), html)
rmSync(out, { recursive: true, force: true })
console.log('video-player.html', (html.length / 1024).toFixed(0), 'KB')
