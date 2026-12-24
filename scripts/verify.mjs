import assert from 'node:assert/strict'
import { appendFileSync, existsSync, statSync, readFileSync, readdirSync } from 'node:fs'
import { unzipSync } from 'fflate'
import { gzipSync } from 'node:zlib'
import { readAndroidManifest, readPeSectionSizes } from './binaryMetadata.mjs'
import { checkPackage } from './packageChecks.mjs'

const [mode, input] = process.argv.slice(2)
const local = mode === 'local'
function latestReleaseDir() {
  const dirs = ['release', ...readdirSync('release').filter(n => /^(master|experiment)-[a-f0-9]+$/.test(n)).map(n=>'release/'+n)]
  const zip = '/bubei-angui-windows-x64.zip'
  const matches = dirs.filter(d=>existsSync(d+zip) && readdirSync(d).some(f=>f.endsWith('.apk')))
  assert(matches.length, '请指定包含双端安装包的目录：npm run size -- release/master-提交号')
  return matches.sort((a,b)=>statSync(b+zip).mtimeMs-statSync(a+zip).mtimeMs)[0]
}
const dir = input || (local ? latestReleaseDir() : 'release')
if (local) console.log('本地成品：'+dir)
assert(['windows', 'android', 'local'].includes(mode), '指定 windows 或 android')
const { version } = JSON.parse(readFileSync('package.json', 'utf8'))
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'))
assert.equal(config.version, version, 'Tauri 与前端版本不一致')

function verifyFrontend(desktop) {
  const root = 'dist/' + (desktop ? 'desktop' : 'android')
  const assets = root + '/assets'
  const parts = readdirSync(assets).filter(f => /\.(js|css)$/.test(f))
    .map(f => readFileSync(assets + '/' + f))
  const web = parts.join('\n')
  for (const token of ['window_scale', 'save_template', '.stepper']) {
    assert.equal(web.includes(token), desktop, '前端平台不匹配: ' + token)
  }
  assert.equal(web.includes('safe-area-inset-top'), !desktop, '手机样式不匹配')
  parts.push(readFileSync(root+'/index.html'))
  return { Web:parts.reduce((n,b)=>n+b.length,0), gzip:parts.reduce((n,b)=>n+gzipSync(b).length,0) }
}

const files = {}
for (const target of local ? ['windows','android'] : [mode]) {
  const desktop = target === 'windows'
  const bytes = {}
  let androidManifest
  function artifact(name, key) {
    const path = dir + '/' + name
    const data = readFileSync(path)
    bytes[key] = data.length
    if (key === 'ZIP') files.portable = path
    if (key === 'Setup' || key === 'APK') files.installer = path
    return data
  }

  if (desktop) {
    const zip = unzipSync(artifact('bubei-angui-windows-x64.zip', 'ZIP'))
    const allowed = ['bubei-angui.exe', 'data/', 'WebView2Loader.dll']
    assert(Object.keys(zip).every(name => allowed.includes(name)), '便携包包含额外文件')
    assert.equal(zip['data/']?.length, 0, '便携包必须包含空 data 目录')
    const exe = Buffer.from(zip['bubei-angui.exe'])
    Object.assign(bytes, { EXE:exe.length }, readPeSectionSizes(exe))
    assert(exe.includes('window_scale') && !exe.includes('PickerPlugin'), '桌面命令或插件异常')
    assert(exe.includes(readFileSync('src-tauri/template.xlsx')), '缺少题库模板')
    const setup = artifact(config.productName + '_' + version + '_x64-setup.exe', 'Setup')
    assert.equal(setup.toString('ascii', 0, 2), 'MZ', '安装程序格式错误')
  } else {
    const apk = unzipSync(artifact(config.productName + '-' + version + '-android-arm64.apk', 'APK'), {
      filter({name,size}) {
        const key = name.endsWith('.so') ? 'SO包内' : name.endsWith('.dex') ? 'DEX' :
          name === 'resources.arsc' ? 'ARSC' : name.startsWith('res/') ? 'res' : null
        if (key) bytes[key] = (bytes[key] || 0) + size
        return true
      }
    })
    androidManifest = readAndroidManifest(apk['AndroidManifest.xml'])
    if (!local) {
      assert.equal(androidManifest.app.allowBackup, false, '正式版必须显式关闭系统备份')
      assert(androidManifest.app.dataExtractionRules, '缺少 Android 12+ 数据提取规则')
    }
    const names = Object.keys(apk)
    assert(names.filter(n => n.startsWith('lib/')).every(n => n.startsWith('lib/arm64-v8a/')), '包含非 ARM64 原生库')
    assert(names.some(n => n.endsWith('.dex') && Buffer.from(apk[n]).includes('Lapp/bubei/angui/PickerPlugin;')), '缺少安卓选择器')
    const name = 'lib/arm64-v8a/libbubei_angui_lib.so'
    const lib = Buffer.from(apk[name])
    bytes.SO = lib.length
    assert(!lib.includes('window_scale') && !lib.includes('save_template'), 'APK 包含桌面命令')
    const compressedName = config.productName + '-' + version + '-android-arm64-compressed.apk'
    if (process.env.BUBEI_COMPARE_APK === '1' || local && existsSync(dir+'/'+compressedName)) {
      const compressed = unzipSync(artifact(compressedName, 'APK压缩'), {
        filter(entry) {
          if (entry.name === name) bytes['SO压缩'] = entry.size
          return true
        }
      })
      const compressedManifest = readAndroidManifest(compressed['AndroidManifest.xml'])
      assert.deepEqual(compressedManifest.permissions, androidManifest.permissions)
      assert.equal(androidManifest.app.extractNativeLibs, false)
      assert.notEqual(compressedManifest.app.extractNativeLibs, false)
      assert.deepEqual(compressedManifest.app, {...androidManifest.app,extractNativeLibs:compressedManifest.app.extractNativeLibs})
      assert(bytes['SO压缩'] < bytes.SO && lib.equals(compressed[name]), '原生库未压缩或两次编译结果不一致')
      assert.deepEqual(Object.keys(compressed).sort(), names.sort())
      for (const entry of names.filter(n=>n.endsWith('.dex')))
        assert(Buffer.from(apk[entry]).equals(compressed[entry]), 'DEX 不一致')
    }
  }
  if (!local) Object.assign(bytes,verifyFrontend(desktop))
  checkPackage(bytes,androidManifest)
}

if (!local && process.env.GITHUB_OUTPUT) {
  for (const [key,path] of Object.entries(files)) appendFileSync(process.env.GITHUB_OUTPUT, key+'='+path+'\n')
}
