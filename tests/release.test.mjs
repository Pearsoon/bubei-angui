import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import test from 'node:test'

test('三端发布：校验全部附件再更新首页，重试不覆盖已发布版本', async t => {
  const bytes = Buffer.from('test')
  const digest = 'sha256:' + createHash('sha256').update(bytes).digest('hex')
  const artifacts = ['exe', 'zip', 'apk', 'dmg'].map((ext, id) => ({
    id, name:'测试.' + ext, size_in_bytes:bytes.length, digest, workflow_run:{head_sha:process.env.GITHUB_SHA},
  }))
  const releases = []
  let latest = {tag_name:'v0.1-build.999999'}
  let head = 'newer'
  let status = 'behind', uploads = 0, published = 0
  t.mock.method(globalThis, 'fetch', async (url, { method, body }) => {
    const { pathname, searchParams } = new URL(url)
    if (pathname.endsWith('/latest')) return Response.json(latest)
    if (pathname.endsWith('/git/ref/heads/master')) return Response.json({object:{sha:head}})
    if (pathname.includes('/compare/')) return Response.json({status})
    if (pathname.endsWith('/artifacts')) return Response.json({artifacts})
    if (pathname.endsWith('/zip')) return new Response(bytes)
    if (pathname.endsWith('/releases') && method === 'GET') return Response.json(releases)
    if (pathname.endsWith('/releases') && method === 'POST') {
      const draft = { ...JSON.parse(body), id:42, assets:[], html_url:'https://example.org/release', upload_url:'https://uploads.github.com/assets{?name}' }
      assert.equal(draft.draft, true)
      releases.push(draft)
      return Response.json(draft)
    }
    const draft = releases[0]
    if (pathname === '/assets') {
      uploads++
      draft.assets.push({name:searchParams.get('name'), state:'uploaded', digest})
      return Response.json({})
    }
    assert(pathname.endsWith('/releases/42'))
    if (method === 'PATCH') {
      assert.deepEqual(JSON.parse(body), {draft:false, make_latest:'true'})
      draft.draft = false
      published++
    }
    return Response.json(draft)
  })
  const run = n => import('../scripts/release.mjs?test=' + n)
  const previous = process.env
  process.env = {...previous, GITHUB_REF_TYPE:'branch', GITHUB_REF_NAME:'master'}
  t.after(() => { process.env = previous })
  process.env.GITHUB_RUN_NUMBER = '10'
  await run(1)
  status = 'identical'
  await run('late')
  assert.equal(releases.length, 0)
  status = 'ahead'
  const last = artifacts.pop()
  await assert.rejects(run(2), /four installers/)
  artifacts.push({...last, digest:'sha256:' + '0'.repeat(64)})
  await assert.rejects(run(3), /Digest mismatch/)
  assert.equal(published, 0)
  artifacts[3] = last
  latest = {tag_name:'v0.3.1',target_commitish:'2993c2b31834794d6055e3064332348e58b1a369'}
  status = 'diverged'
  await assert.rejects(run('stale'), /Stale master build/)
  head = process.env.GITHUB_SHA
  await run(4)
  await run(5)
  assert.equal(uploads, 4)
  assert.equal(published, 1)
  const links = [...readFileSync('README.md','utf8').matchAll(/releases\/latest\/download\/([^)]+)/g)]
  assert.deepEqual(releases[0].assets.map(a => a.name).sort(), links.map(m => m[1]).sort())
})
