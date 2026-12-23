import assert from 'node:assert/strict'
import { appendFileSync, readFileSync, readdirSync } from 'node:fs'
import { unzipSync } from 'fflate'

const [target, dir = 'release'] = process.argv.slice(2)
assert(['windows', 'android'].includes(target), '指定 windows 或 android')
const desktop = target === 'windows'
const { version } = JSON.parse(readFileSync('package.json', 'utf8'))
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'))
assert.equal(config.version, version, 'Tauri 与前端版本不一致')

const assets = 'dist/' + (desktop ? 'desktop' : 'android') + '/assets'
const web = readdirSync(assets).filter(f => /\.(js|css)$/.test(f))
  .map(f => readFileSync(assets + '/' + f, 'utf8')).join('\n')
for (const token of ['window_scale', 'save_template', '.stepper']) {
  assert.equal(web.includes(token), desktop, '前端平台不匹配: ' + token)
}
assert.equal(web.includes('safe-area-inset-top'), !desktop, '手机样式不匹配')

const files = []
function artifact(name, limit) {
  const path = dir + '/' + name
  const data = readFileSync(path)
  const mib = data.length / 1048576
  const line = name + ': ' + mib.toFixed(3) + ' MiB (' + data.length + ' bytes)'
  console.log(line)
  if (mib > limit) console.warn('::warning::' + line + ' > ' + limit + ' MiB')
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, '- ' + line + '\n')
  files.push(path)
  return data
}

if (desktop) {
  const zip = unzipSync(artifact('bubei-angui-windows-x64.zip', 1.75))
  const allowed = ['bubei-angui.exe', 'portable.flag', 'WebView2Loader.dll']
  assert(Object.keys(zip).every(name => allowed.includes(name)), '便携包包含额外文件')
  assert(zip['portable.flag'], '缺少便携标志')
  const exe = Buffer.from(zip['bubei-angui.exe'])
  assert(exe.includes('window_scale') && !exe.includes('PickerPlugin'), '桌面命令或插件异常')
  assert(exe.includes(readFileSync('src-tauri/template.xlsx')), '缺少题库模板')
  const setup = artifact(config.productName + '_' + version + '_x64-setup.exe', 1.6)
  assert.equal(setup.toString('ascii', 0, 2), 'MZ', '安装程序格式错误')
} else {
  const apk = unzipSync(artifact(config.productName + '-' + version + '-android-arm64.apk', 6.25))
  const names = Object.keys(apk)
  assert(names.filter(n => n.startsWith('lib/')).every(n => n.startsWith('lib/arm64-v8a/')), '包含非 ARM64 原生库')
  assert(names.some(n => n.endsWith('.dex') && Buffer.from(apk[n]).includes('Lapp/bubei/angui/PickerPlugin;')), '缺少安卓选择器')
  const lib = Buffer.from(apk['lib/arm64-v8a/libbubei_angui_lib.so'])
  assert(!lib.includes('window_scale') && !lib.includes('save_template'), 'APK 包含桌面命令')
}

if (process.env.GITHUB_OUTPUT) {
  appendFileSync(process.env.GITHUB_OUTPUT, 'files<<END\n' + files.join('\n') + '\nEND\n')
}
