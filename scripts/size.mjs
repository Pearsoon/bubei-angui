import { readFileSync, writeFileSync, appendFileSync, existsSync } from 'node:fs'
import { unzipSync } from 'fflate'
import { nativeSizes } from './native.mjs'

const { GITHUB_SHA, GITHUB_STEP_SUMMARY, GITHUB_REPOSITORY, GITHUB_RUN_ID, GH_TOKEN, BUBEI_LINK_MAP } = process.env
const baseline = {
  commit: '914b80b',
  windows: { EXE:3143168, ZIP:1724023, Setup:1545254, '.text':2118144, '.rdata':896512, '.rsrc':30720, Web:168656, gzip:63713 },
  android: { APK:6166703, SO:4614680, 'SO包内':4614680, DEX:689994, ARSC:390244, res:337862, Web:167218, gzip:63196 }
}
const budgets = { ZIP:1.75, Setup:1.6, APK:6.25, EXE:3.2 }
const allowed = ['android.permission.INTERNET','app.bubei.angui.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION']

// Only Build produces reports. A manual run may have built just one platform.
async function previous(platform) {
  const fallback = { commit:baseline.commit, bytes:baseline[platform] }
  if (!GH_TOKEN || !GITHUB_RUN_ID) return fallback
  const api = async path => {
    const response = await fetch('https://api.github.com/repos/'+GITHUB_REPOSITORY+'/actions/'+path, {
      headers:{ Authorization:'Bearer '+GH_TOKEN }, signal:AbortSignal.timeout(6000)
    })
    if (!response.ok) throw Error('HTTP '+response.status)
    return response
  }
  try {
    const name = 'size-'+platform
    const runs = await (await api('workflows/build.yml/runs?branch=master&status=success&per_page=30')).json()
    const list = await (await api('artifacts?name='+name+'&per_page=100')).json()
    const run = runs.workflow_runs.find(r => r.id < Number(GITHUB_RUN_ID) && r.head_repository?.full_name === GITHUB_REPOSITORY &&
      list.artifacts.some(a => a.workflow_run?.id === r.id && !a.expired))
    if (!run) return fallback
    const item = list.artifacts.find(a => a.workflow_run?.id === run.id && a.name === name && !a.expired && a.size_in_bytes < 100000)
    if (!item) return fallback
    const data = await (await api('artifacts/'+item.id+'/zip')).arrayBuffer()
    const file = name+'.json'
    const entries = unzipSync(new Uint8Array(data), { filter: e => e.name === file && e.originalSize < 200000 })
    const old = JSON.parse(new TextDecoder().decode(entries[file]))
    if (old.schema === 1 && old.commit === run.head_sha && old.platform === platform && old.bytes) return old
  } catch (e) { console.warn('历史报告不可用，使用固定基线：'+e.message.slice(0,80)) }
  return fallback
}

export async function report(platform, dir, bytes, privacy, local) {
  const old = local ? { commit:baseline.commit, bytes:baseline[platform] } : await previous(platform)
  const native = !local && BUBEI_LINK_MAP && existsSync(BUBEI_LINK_MAP) ? nativeSizes(BUBEI_LINK_MAP, platform==='windows') : {}
  const lines = ['### '+platform+' · 对比 '+old.commit.slice(0,7), '', '| 项目 | 当前 B | 变化 B | 变化率 |','|---|---:|---:|---:|']
  const warnings = []
  function row(key, size, before) {
    const diff = size - before
    const sign = diff > 0 ? '+' : ''
    lines.push('| '+key+' | '+size+' | '+(before ? sign+diff+' | '+sign+(100*diff/before).toFixed(2)+'%' : '— | —')+' |')
  }
  for (const [key,size] of Object.entries(bytes)) {
    const before = old.bytes[key]
    row(key, size, before)
    if (size > budgets[key]*1048576) warnings.push(key+' 超出 '+budgets[key]+' MiB 预算')
    if (before && size-before > Math.max(8192, before*0.03)) warnings.push(key+' 增长超过 3% 且大于 8 KiB')
  }
  if (privacy) {
    lines.push('', '权限：'+(privacy.permissions.join('、') || '无'), '', '备份 allowBackup：'+(privacy.app.allowBackup ?? '未显式设置')+'；规则：'+(privacy.app.dataExtractionRules ?? '未声明')+'；原生库提取：'+(privacy.app.extractNativeLibs ?? '未指定'))
    for (const p of privacy.permissions) if (!allowed.includes(p) || old.privacy && !old.privacy.permissions.includes(p)) warnings.push('新增或未批准权限：'+p)
    for (const k of ['allowBackup','usesCleartextTraffic']) if (privacy.app[k] === true || old.privacy?.app[k] === false && privacy.app[k] !== false) warnings.push(k+' 开启或不再禁用')
  }
  const top = Object.entries(native).sort((a,b)=>b[1]-a[1])
  if (top.length) {
    lines.push('', '链接符号估算 Top 10（B，LTO 和内联影响归属；未覆盖部分不分摊）','','| 模块 | 当前 B | 变化 B | 变化率 |','|---|---:|---:|---:|')
    for (const [key,size] of top.slice(0,10)) row(key,size,old.native?.[key])
  } else if (!local && BUBEI_LINK_MAP) warnings.push('无可识别的链接符号')
  const summary = lines.join('\n')+'\n'
  console.log(summary)
  for (const warning of warnings) console.warn('::warning::'+warning)
  if (!local) {
    const delta = Object.fromEntries(Object.entries(bytes)
      .filter(([key,size]) => Number.isFinite(old.bytes[key]) && size !== old.bytes[key])
      .map(([key,size]) => [key,size-old.bytes[key]]))
    const json = {schema:1, commit:GITHUB_SHA || 'local', platform, base:old.commit, delta, bytes, privacy, native, warnings}
    console.log('AUDIT '+platform+' '+old.commit.slice(0,7)+' '+JSON.stringify({delta,warnings}))
    writeFileSync(dir+'/size-'+platform+'.json', JSON.stringify(json,null,2))
    if (process.env.GITHUB_OUTPUT) {
      const sizes = ['EXE','ZIP','Setup','APK','APK压缩'].filter(k=>bytes[k]).map(k=>k+' '+bytes[k]+' B')
      appendFileSync(process.env.GITHUB_OUTPUT, 'summary='+sizes.join(' | ')+' | 告警 '+warnings.length+'\n')
    }
    if (GITHUB_STEP_SUMMARY) appendFileSync(GITHUB_STEP_SUMMARY, summary+'\n'+warnings.map(w=>'- '+w).join('\n')+'\n')
  }
}
