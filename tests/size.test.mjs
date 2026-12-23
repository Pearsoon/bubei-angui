import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { zipSync, strToU8 } from 'fflate'

test('单端构建跳过缺少本平台报告的提交，只读取小报告并输出包大小', async t => {
  const dir = mkdtempSync(join(tmpdir(),'size-test-'))
  t.after(()=>rmSync(dir,{recursive:true,force:true}))
  const output = join(dir,'output')
  const repo = 'test/bank'
  Object.assign(process.env, { GITHUB_REPOSITORY:repo, GITHUB_RUN_ID:'3', GH_TOKEN:'test',
    GITHUB_OUTPUT:output, GITHUB_STEP_SUMMARY:'', BUBEI_LINK_MAP:'' })
  const old = {schema:1, platform:'windows', commit:'abc', bytes:{ZIP:90}}
  const calls = []
  t.mock.method(globalThis,'fetch',async url=>{
    const path = url.split('/actions/')[1].split('?')[0]
    calls.push(path)
    if (path==='workflows/build.yml/runs') return Response.json({workflow_runs:[2,1].map(id=>
      ({id,head_sha:id===1?'abc':'def',head_repository:{full_name:repo}}))})
    if (path==='artifacts') return Response.json({artifacts:[
      {id:42,workflow_run:{id:1},name:'size-windows',size_in_bytes:500}
    ]})
    return new Response(zipSync({'size-windows.json':strToU8(JSON.stringify(old))}))
  })
  const {report} = await import('../scripts/size.mjs')
  await report('windows',dir,{ZIP:100},null,false)
  assert.deepEqual(calls,['workflows/build.yml/runs','artifacts','artifacts/42/zip'])
  assert.equal(JSON.parse(readFileSync(join(dir,'size-windows.json'),'utf8')).delta.ZIP,10)
  assert.equal(readFileSync(output,'utf8').trim(),'summary=ZIP 100 B | 告警 0')
})
