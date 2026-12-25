import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'

const { GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_RUN_NUMBER, GITHUB_SHA, GITHUB_REF_TYPE, GITHUB_REF_NAME, GH_TOKEN } = process.env
const repo = `https://api.github.com/repos/${GITHUB_REPOSITORY}`
const { version } = JSON.parse(readFileSync('package.json', 'utf8'))
const tag = GITHUB_REF_TYPE === 'tag' ? GITHUB_REF_NAME : `v${version}-build.${GITHUB_RUN_NUMBER}`
const names = {
  exe: 'bubei-angui-windows-x64-setup.exe',
  zip: 'bubei-angui-windows-x64.zip',
  apk: 'bubei-angui-android-arm64.apk',
  dmg: 'bubei-angui-macos-universal.dmg',
}

async function api(path, method = 'GET', body) {
  const binary = Buffer.isBuffer(body)
  const response = await fetch(binary ? path : repo + path, {
    method,
    headers: {
      Authorization: `Bearer ${GH_TOKEN}`,
      'Content-Type': binary ? 'application/octet-stream' : 'application/json',
    },
    body: binary ? body : JSON.stringify(body),
  })
  if (response.status === 404 && path === '/releases/latest') return null
  if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`)
  if (path.endsWith('/zip')) return Buffer.from(await response.arrayBuffer())
  return response.json()
}

async function publish() {
  const latest = await api('/releases/latest')
  // The last release before the master history reset has no common ancestor with the new root.
  if (latest?.tag_name === 'v0.3.1' && latest.target_commitish === '2993c2b31834794d6055e3064332348e58b1a369' && GITHUB_REF_NAME === 'master' && GITHUB_REF_TYPE === 'branch') {
    assert.equal((await api('/git/ref/heads/master')).object.sha, GITHUB_SHA, 'Stale master build')
  } else if (latest) {
    // A late retry must not move the download links back to an older commit.
    const { status } = await api(`/compare/${encodeURIComponent(latest.tag_name)}...${GITHUB_SHA}`)
    const latestRun = latest.tag_name.match(/-build\.(\d+)$/)?.[1]
    if (status === 'behind' || (status === 'identical' && Number(latestRun) > Number(GITHUB_RUN_NUMBER))) {
      return console.log('Skipping an older build')
    }
    assert(['ahead', 'identical'].includes(status), 'Release history diverged')
  }
  const { artifacts } = await api(`/actions/runs/${GITHUB_RUN_ID}/artifacts`)
  const files = new Map()
  for (const artifact of artifacts) {
    const name = names[artifact.name.split('.').pop()]
    assert(typeof name === 'string' && !files.has(name) && !artifact.expired && artifact.size_in_bytes > 0, artifact.name)
    assert.equal(artifact.workflow_run.head_sha, GITHUB_SHA)
    assert.match(artifact.digest, /^sha256:[a-f0-9]{64}$/)
    files.set(name, artifact)
  }
  assert.equal(files.size, Object.keys(names).length, 'Expected all four installers')

  const releases = await api('/releases?per_page=100')
  let draft = releases.find(r => r.tag_name === tag)
  if (draft && !draft.draft) return console.log('Already published:', draft.html_url)
  if (draft) assert.equal(draft.target_commitish, GITHUB_SHA)
  else draft = await api('/releases', 'POST', {
    tag_name: tag, target_commitish: GITHUB_SHA, name: `不背安规 ${tag}`, draft: true,
    body: 'Windows x64（安装版、便携版） · Android ARM64 · macOS 通用测试版（未经 Apple 公证）',
  })

  // Resume an interrupted draft without replacing any published assets.
  const upload = draft.upload_url.split('{')[0]
  assert.equal(new URL(upload).origin, 'https://uploads.github.com')
  for (const [name, artifact] of files) {
    if (draft.assets.some(asset => asset.name === name)) continue
    const data = await api(`/actions/artifacts/${artifact.id}/zip`)
    assert.equal('sha256:' + createHash('sha256').update(data).digest('hex'), artifact.digest, 'Digest mismatch: ' + name)
    await api(`${upload}?name=${name}`, 'POST', data)
  }
  const path = '/releases/' + draft.id
  const { assets } = await api(path)
  assert.equal(assets.length, files.size)
  for (const [name, artifact] of files) {
    const asset = assets.find(a => a.name === name)
    assert(asset, name)
    assert.equal(asset.state, 'uploaded')
    assert.equal(asset.digest, artifact.digest)
  }
  const release = await api(path, 'PATCH', { draft: false, make_latest: 'true' })
  console.log(release.html_url)
}

await publish()
