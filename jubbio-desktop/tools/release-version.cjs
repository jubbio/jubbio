const fs = require('node:fs')
const path = require('node:path')

const manifest = fs.readFileSync(path.join(__dirname, '../Cargo.toml'), 'utf8')
const version = manifest.match(/^version\s*=\s*"(\d+\.\d+\.\d+)"[ \t]*\r?$/m)?.[1]
if (!version) throw new Error('Cargo.toml must contain a stable release version')
if (process.env.GITHUB_REF_TYPE === 'tag' && process.env.GITHUB_REF_NAME !== `v${version}`) {
  throw new Error(`${process.env.GITHUB_REF_NAME} does not match Cargo.toml version ${version}`)
}
if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `version=${version}\n`)
console.log(version)
