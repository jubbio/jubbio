// Signs the update feed (`latest.yml`) so the client can trust what the feed says (the installer's SHA-512).
// Ed25519, only Node's own `crypto`, no other tool.
//
//   node tools/update-sign.cjs keygen --out update-signing-key.pem
//       Creates the key pair. Prints the PUBLIC key (base64): put it into `src/updater/update_key.pub` and ship
//       a client version with it. Keep the .pem OUT of the repository (a CI secret, e.g. JUBBIO_UPDATE_SIGNING_KEY).
//
//   node tools/update-sign.cjs sign --file release/native/latest.yml [--key update-signing-key.pem]
//       Writes `latest.yml.sig` next to the feed (base64 of the 64-byte signature over the file's exact bytes).
//       Without --key the PEM text is read from the environment variable JUBBIO_UPDATE_SIGNING_KEY.
//       Upload `latest.yml.sig` together with `latest.yml` (same folder / same release).
//
//   node tools/update-sign.cjs verify --file release/native/latest.yml --public <base64 public key>
//       Checks a signature the way the client does (use it in CI after signing).
//
// Order of a release: build and hash the installer (tools/update-feed.cjs), sign the feed, upload installer,
// `latest.yml` and `latest.yml.sig`.
const fs = require('fs')
const crypto = require('crypto')
const path = require('path')

const [command, ...args] = process.argv.slice(2)
const option = name => {
  const index = args.indexOf(`--${name}`)
  return index >= 0 ? args[index + 1] : undefined
}
const fail = message => {
  console.error(message)
  process.exit(1)
}
// the raw 32 bytes of an Ed25519 public key (a public KeyObject, or a private one it is derived from)
const rawPublic = key => {
  const publicKey = key.type === 'private' ? crypto.createPublicKey(key) : key
  return publicKey.export({ type: 'spki', format: 'der' }).subarray(-32)
}
const signingKey = () => {
  const pem = option('key') ? fs.readFileSync(option('key'), 'utf8') : process.env.JUBBIO_UPDATE_SIGNING_KEY
  if (!pem) fail('give --key <pem file> or set JUBBIO_UPDATE_SIGNING_KEY')
  const key = crypto.createPrivateKey(pem)
  if (key.asymmetricKeyType !== 'ed25519') fail('the key is not an Ed25519 key')
  return key
}

if (command === 'keygen') {
  const out = option('out')
  if (!out) fail('--out <file> is required (where the private key is written)')
  if (fs.existsSync(out)) fail(`${out} already exists, it is not overwritten`)
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519')
  fs.writeFileSync(out, privateKey.export({ type: 'pkcs8', format: 'pem' }), { mode: 0o600, flag: 'wx' })
  console.log(`private key written to ${out} (do not commit it)`)
  console.log('public key (base64) for src/updater/update_key.pub:')
  console.log(rawPublic(publicKey).toString('base64'))
} else if (command === 'sign') {
  const file = option('file')
  if (!file) fail('--file <latest.yml> is required')
  const privateKey = signingKey()
  const signature = crypto.sign(null, fs.readFileSync(file), privateKey)
  fs.writeFileSync(`${file}.sig`, signature.toString('base64') + '\n')
  console.log(`wrote ${file}.sig`)
  console.log(`public key (base64): ${rawPublic(privateKey).toString('base64')}`)
} else if (command === 'check-key') {
  const expected = fs.readFileSync(path.join(__dirname, '../src/updater/update_key.pub'), 'utf8').trim()
  const actual = rawPublic(signingKey()).toString('base64')
  if (expected !== actual) fail('the signing key does not match src/updater/update_key.pub')
  console.log('release signing key matches the embedded public key')
} else if (command === 'verify') {
  const file = option('file')
  const publicKey = option('public')
  if (!file || !publicKey) fail('--file <latest.yml> and --public <base64 public key> are required')
  const raw = Buffer.from(publicKey, 'base64')
  if (raw.length !== 32) fail('the public key is not 32 bytes')
  // SPKI prefix of an Ed25519 key, then the raw 32 bytes
  const key = crypto.createPublicKey({ key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), raw]), format: 'der', type: 'spki' })
  const signature = Buffer.from(fs.readFileSync(`${file}.sig`, 'utf8').trim(), 'base64')
  const ok = crypto.verify(null, fs.readFileSync(file), key, signature)
  console.log(ok ? 'signature OK' : 'signature DOES NOT MATCH')
  process.exit(ok ? 0 : 1)
} else {
  fail('usage: update-sign.cjs keygen --out <pem> | check-key [--key <pem>] | sign --file <latest.yml> [--key <pem>] | verify --file <latest.yml> --public <base64>')
}
