// Run with Node from the workspace after a change to web profile artwork.
// Uses the web app's esbuild and a local installation of Playwright with Chrome.
// Each frame is independently decodable, with no disposal dependency on the previous one.
const fs = require('node:fs')
const path = require('node:path')
const root = path.resolve(__dirname, '../..')
const dir = path.join(root, 'src/components/app/profileEffects')
const out = path.join(__dirname, '../assets/profile-effects')
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright')
const esbuild = require(path.join(root, 'node_modules/esbuild'))
const read = file => fs.readFileSync(path.join(dir, file), 'utf8')
const source = file => fs.readFileSync(path.join(dir, file)).toString('base64')

function number(n, size) {
  const b = Buffer.alloc(size)
  b.writeUIntLE(n, 0, size)
  return b
}
function chunk(tag, ...parts) {
  const data = Buffer.concat(parts)
  return Buffer.concat([Buffer.from(tag), number(data.length, 4), data, Buffer.alloc(data.length % 2)])
}
function animatedWebP({ width, height, frames, duration }, once) {
  const rect = [number(width-1, 3), number(height-1, 3)]
  return chunk('RIFF', Buffer.from('WEBP'),
    chunk('VP8X', number(0x12, 4), ...rect),
    chunk('ANIM', number(0, 4), number(once ? 1 : 0, 2)),
    ...frames.map((data, i) => {
      const still = Buffer.from(data, 'base64')
      const parts = []
      for (let at = 12; at < still.length;) {
        const length = still.readUInt32LE(at + 4)
        const end = at + 8 + length + length % 2
        if (['VP8 ', 'VP8L', 'ALPH'].includes(still.toString('ascii', at, at+4))) parts.push(still.subarray(at, end))
        at = end
      }
      const delay = Math.round((i+1)*duration/frames.length) - Math.round(i*duration/frames.length)
      return chunk('ANMF', Buffer.alloc(6), ...rect, number(delay, 3), number(2, 1), ...parts)
    }))
}

async function render({ kind, key, data, profileHeight = 840, floor = false }) {
  const c = document.createElement('canvas')
  const profile = kind === 'profile'
  const mini = kind === 'mini'
  // Draw the original vectors and canvas scenes at presentation resolution.
  // Web draws at a fixed logical width of 320 and derives the scene height
  // from its host. Keep the picker's landscape composition independent.
  const width = c.width = profile ? 448 : mini ? 328 : 224
  const height = c.height = profile ? profileHeight : mini ? 112 : 224
  const ctx = c.getContext('2d', {willReadFrequently:true})
  const encode = poster => {
    if (!poster && profile && !floor) {
      // Limit alpha noise in smooth glows without changing the end points.
      const pixels = ctx.getImageData(0,0,c.width,c.height)
      for (let i=3;i<pixels.data.length;i+=4) pixels.data[i]=Math.round(pixels.data[i]/4)*4
      ctx.putImageData(pixels,0,0)
    }
    return c.toDataURL('image/webp', poster ? 0.96 : profile ? 0.88 : 0.9).split(',')[1]
  }
  const scene = profile && window.fx.scenes[key]
  const duration = profile ? scene.duration : 4000
  const count = Math.round(duration * (mini ? 16 : 24) / 1000)
  const frames = []
  const img = new Image()
  let svg, animations
  if (profile && scene.art) await window.fx.loadSprites(scene.art)
  if (mini) {
    document.body.innerHTML = data.replaceAll(':target', 'svg')
    svg = document.querySelector('svg')
    svg.setAttribute('width', width)
    svg.setAttribute('height', height)
    animations = document.getAnimations()
    if (!animations.length) throw Error('No SVG timeline for '+key)
    for (const a of animations) a.pause()
  } else if (!profile) {
    img.src = 'data:image/webp;base64,'+data
    await img.decode()
  }

  async function draw(t, poster) {
    ctx.clearRect(0, 0, c.width, c.height)
    ctx.save()
    ctx.imageSmoothingQuality = 'high'
    if (mini) {
      for (const a of animations) a.currentTime = t*duration
      const copy = svg.cloneNode(true)
      const from = [...svg.querySelectorAll('*')]
      const to = [...copy.querySelectorAll('*')]
      for (const a of animations) {
        const el = a.effect.target
        const style = getComputedStyle(el)
        const dest = to[from.indexOf(el)]
        for (const prop of ['transform', 'transform-origin', 'opacity', 'stroke-dashoffset', 'fill', 'stroke-width']) {
          dest.style.setProperty(prop, style.getPropertyValue(prop))
        }
      }
      copy.querySelector('style').textContent += ' * { animation: none !important; }'
      img.src = 'data:image/svg+xml;charset=UTF-8,' + encodeURIComponent(new XMLSerializer().serializeToString(copy))
      await img.decode()
      ctx.drawImage(img, 0, 0)
      ctx.globalCompositeOperation = 'destination-in'
      const fade = ctx.createLinearGradient(0,0,width,0)
      for (const [x, color] of [[0.01,'#0000'],[0.2,'#0002'],[0.65,'#000c'],[0.98,'#000']]) fade.addColorStop(x,color)
      ctx.fillStyle = fade
      ctx.fillRect(0,0,width,height)
    } else if (profile) {
      const scale = width / 320
      const h = height / scale
      const line = window.fx.LINE
      if (poster || !scene.floor) window.fx.paint(c,key,t)
      else {
        // The client pins the two halves of these scenes to the top and the foot of the card.
        ctx.scale(scale, scale)
        ctx.lineJoin = ctx.lineCap = 'round'
        const card = line + 118
        if (floor) ctx.translate(0, h - card)
        ;(floor ? scene.floor : scene.draw)(ctx, t, card, line)
        ctx.setTransform(1,0,0,1,0,0)
      }
      if (!poster) {
        // Same text and portrait protection as profileEffect.css.
        const mask = document.createElement('canvas')
        mask.width = width
        mask.height = height
        const m = mask.getContext('2d')
        m.scale(scale, scale)
        const shade = (gradient, stops) => {
          for (const [at, color] of stops) gradient.addColorStop(at, color)
          m.fillStyle = gradient
        }
        const ellipse = (x,y,rx,ry,stops) => {
          m.save()
          m.translate(x,y)
          m.scale(rx,ry)
          shade(m.createRadialGradient(0,0,0,0,0,1), stops)
          m.fillRect(-x/rx,-y/ry,320/rx,h/ry)
          m.restore()
        }
        if (scene.floor) {
          shade(m.createLinearGradient(0,0,320,0), [[0.3,'#0004'], [0.8,'#000c']])
          m.fillRect(0,0,320,h)
          if (!floor) {
            shade(m.createLinearGradient(0,line-18,0,line+28), [[0,'#000'], [1,'#0000']])
            m.fillRect(0,0,320,h)
          }
        } else ellipse(29,232,141,134,[[0,'#0004'], [0.97,'#000']])
        if (!floor) {
          m.globalCompositeOperation = 'destination-in'
          ellipse(58,line-39,60,60,[[0.14,'#0001'], [0.47,'#0003'], [1,'#000']])
        }
        ctx.setTransform(1,0,0,1,0,0)
        ctx.globalCompositeOperation = 'destination-in'
        // Fade in time only. The perimeter artwork reaches all four edges.
        ctx.globalAlpha = window.fx.smooth(0,0.09,t) * window.fx.smooth(1,0.76,t)
        ctx.drawImage(mask,0,0)
      }
    } else {
      ctx.scale(width/112,height/112)
      ctx.translate(6,6)
      ctx.lineJoin = ctx.lineCap = 'round'
      if (poster) ctx.drawImage(img,0,0,100,100)
      else window.fx.decorations[key](ctx,img,t*duration/1000)
    }
    ctx.restore()
    return encode(poster)
  }
  if (profile) {
    c.width = 480
    c.height = 240
  }
  const poster = await draw(profile ? scene.sample : 0, true)
  if (profile) {
    c.width = width
    c.height = height
  }
  for (let i=0; i<count; i++) frames.push(await draw(i / (profile ? count-1 : count), false))
  if (new Set(frames).size < count / 3) throw Error('Missing motion in '+key)
  return { width, height, duration, poster, frames, floor: !!(profile && scene.floor) }
}

async function main() {
  const bundle = await esbuild.build({
    stdin: { contents: `
      export { paint as decorations } from './avatar/playback'
      export { paint, scenes } from './profileMotion'
      export { smooth, LINE } from './scenes/drawing'
      export { loadSprites } from './scenes/sprites'
    `, resolveDir: dir },
    bundle:true, write:false, globalName:'fx', format:'iife', loader:{'.webp':'dataurl'},
    plugins:[{name:'web-art',setup(build) {
      build.onLoad({filter:/[\\/](profileMotion|playback)\.ts$/}, ({path:file}) => ({
        contents: fs.readFileSync(file, 'utf8')+'\nexport { paint'+(file.endsWith('profileMotion.ts')?', scenes':'')+' }', loader:'ts',
      }))
    }}],
  })
  const browser = await chromium.launch({channel:'chrome', headless:true})
  try {
    const page = await browser.newPage()
    await page.route('**/*', r => r.abort())
    await page.addScriptTag({content:bundle.outputFiles[0].text})
    const mini = Object.fromEntries([...read('miniBackground.css').matchAll(/mini-background='(\w+)'\]\s*\{\s*--mini-art: url\('\.\/(.*?)'\)/g)].map(m=>[m[1],m[2]]))
    const avatar = Object.fromEntries([...read('AvatarEffect.tsx').matchAll(/import (\w+) from '\.\/(art\/avatar\/.*?\.webp)'/g)].map(m=>[m[1],m[2]]))
    const map = Object.fromEntries([...read('AvatarEffect.tsx').matchAll(/^  (\w+): (\w+),$/gm)].map(m=>[m[1],m[2]]))
    const keys = await page.evaluate(()=>({avatar:Object.keys(fx.decorations),profile:Object.keys(fx.scenes)}))
    keys.mini = Object.keys(mini)
    fs.mkdirSync(out,{recursive:true})
    for (const [kind,ids] of Object.entries(keys)) {
      if (ids.length!==10) throw Error('Check web catalogue '+kind)
      for (const key of ids) {
        if (process.argv.length > 2 && !process.argv.slice(2).some(arg => arg === kind || arg === key)) continue
        const data = kind==='mini' ? read(mini[key]) : kind==='avatar' ? source(avatar[map[key]||key]) : null
        const result = await page.evaluate(render,{kind,key,data})
        const name = path.join(out,key)
        fs.writeFileSync(name+'.webp',Buffer.from(result.poster,'base64'))
        fs.writeFileSync(name+'.motion.webp',animatedWebP(result,kind==='profile'))
        console.log(kind,key,result.frames.length)
        if (result.floor) {
          const foot = await page.evaluate(render,{kind,key,data,profileHeight:238,floor:true})
          fs.writeFileSync(name+'.floor.motion.webp',animatedWebP(foot,true))
          console.log(kind,key,'floor',foot.frames.length)
        }
        // These two scenes grow branches from opposite corners. Draw them at
        // the target proportions so the branches survive a centered crop.
        if (kind === 'profile' && (key === 'petals' || key === 'fireflies')) {
          for (const [variant, profileHeight] of [['compact', 528], ['tall', 1024]]) {
            const alternate = await page.evaluate(render,{kind,key,data,profileHeight})
            fs.writeFileSync(name+'.'+variant+'.motion.webp',animatedWebP(alternate,true))
            console.log(kind,key,variant,alternate.frames.length)
          }
        }
      }
    }
  }finally{await browser.close()}
}
main().catch(err=>{console.error(err);process.exitCode=1})
