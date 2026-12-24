import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { appendFileSync, existsSync, statSync, readFileSync, readdirSync } from 'node:fs'
import { unzipSync } from 'fflate'
import { gzipSync } from 'node:zlib'
import { readAndroidManifest, readPeSectionSizes } from './binaryMetadata.mjs'
import { checkPackage } from './packageChecks.mjs'

const [mode, input] = process.argv.slice(2)
const local = mode === 'local'
const { version } = JSON.parse(readFileSync('package.json', 'utf8'))
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'))
assert.equal(config.version, version, 'Tauri 与前端版本不一致')

const apkName = config.productName + '-' + version + '-android-arm64.apk'
const setupName = config.productName + '_' + version + '_x64-setup.exe'
const zipName = 'bubei-angui-windows-x64.zip'

function latestReleaseDir() {
  let latest, newest = -Infinity
  for (const name of ['', ...readdirSync('release')]) {
    if (name && !/^(master|experiment)-[a-f0-9]+$/.test(name)) continue
    const path = name ? 'release/' + name : 'release'
    const zip = statSync(path+'/'+zipName, {throwIfNoEntry:false})
    if (zip?.isFile() && zip.mtimeMs > newest && existsSync(path+'/'+apkName) && existsSync(path+'/'+setupName)) {
      latest = path
      newest = zip.mtimeMs
    }
  }
  assert(latest, '请指定包含双端安装包的目录：npm run size -- release/master-提交号')
  return latest
}
const dir = input || (local ? latestReleaseDir() : 'release')
if (local) console.log('本地成品：'+dir)
assert(['windows', 'android', 'macos', 'local'].includes(mode), '指定 windows、android 或 macos')

// fflate entries may be subarrays, so retain both the offset and length.
function asBuffer(bytes) {
  return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength)
}

function verifyFrontend(desktop) {
  const root = 'dist/' + (desktop ? 'desktop' : 'android')
  const assets = root + '/assets'
  const parts = readdirSync(assets).filter(f => /\.(js|css)$/.test(f))
    .map(f => readFileSync(assets + '/' + f))
  const contains = token => parts.some(part => part.includes(token))
  for (const token of ['window_scale', '.stepper']) {
    assert.equal(contains(token), desktop, '前端平台不匹配: ' + token)
  }
  assert.equal(contains('safe-area-inset-top'), !desktop, '手机样式不匹配')
  parts.push(readFileSync(root+'/index.html'))
  return { Web:parts.reduce((n,b)=>n+b.length,0), gzip:parts.reduce((n,b)=>n+gzipSync(b).length,0) }
}

const files = {}
for (const target of local ? ['windows','android'] : [mode]) {
  const desktop = target !== 'android'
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

  if (target === 'macos') {
    const bundle = 'src-tauri/target/universal-apple-darwin/release/bundle'
    const app = bundle + '/macos/' + config.productName + '.app'
    const executable = execFileSync('plutil', ['-extract', 'CFBundleExecutable', 'raw', app + '/Contents/Info.plist'], { encoding:'utf8' }).trim()
    execFileSync('lipo', [app + '/Contents/MacOS/' + executable, '-verify_arch', 'arm64', 'x86_64'])
    execFileSync('codesign', ['--verify', '--deep', '--strict', app])
    const images = readdirSync(bundle + '/dmg').filter(name => name.endsWith('.dmg'))
    assert.equal(images.length, 1, '应生成一个通用 DMG')
    files.installer = bundle + '/dmg/' + images[0]
    execFileSync('hdiutil', ['verify', files.installer])
    bytes.DMG = statSync(files.installer).size
  } else if (desktop) {
    const zip = unzipSync(artifact(zipName, 'ZIP'))
    const allowed = ['bubei-angui.exe', 'data/', 'WebView2Loader.dll']
    assert(Object.keys(zip).every(name => allowed.includes(name)), '便携包包含额外文件')
    assert.equal(zip['data/']?.length, 0, '便携包必须包含空 data 目录')
    const exe = asBuffer(zip['bubei-angui.exe'])
    Object.assign(bytes, { EXE:exe.length }, readPeSectionSizes(exe))
    assert(exe.includes('window_scale') && !exe.includes('PickerPlugin'), '桌面命令或插件异常')
    const setup = artifact(setupName, 'Setup')
    assert.equal(setup.toString('ascii', 0, 2), 'MZ', '安装程序格式错误')
  } else {
    const library = 'lib/arm64-v8a/libbubei_angui_lib.so'
    const apk = unzipSync(artifact(apkName, 'APK'), {
      filter({name,size}) {
        const key = name.endsWith('.so') ? 'SO包内' : name.endsWith('.dex') ? 'DEX' :
          name === 'resources.arsc' ? 'ARSC' : name.startsWith('res/') ? 'res' : null
        if (key) bytes[key] = (bytes[key] || 0) + size
        if (name.startsWith('lib/')) assert(name.startsWith('lib/arm64-v8a/'), '包含非 ARM64 原生库')
        return name === 'AndroidManifest.xml' || name === library || name.endsWith('.dex')
      }
    })
    androidManifest = readAndroidManifest(apk['AndroidManifest.xml'])
    if (!local) {
      assert.equal(androidManifest.app.allowBackup, false, '正式版必须显式关闭系统备份')
      assert(androidManifest.app.dataExtractionRules, '缺少 Android 12+ 数据提取规则')
    }
    assert(Object.keys(apk).some(n => n.endsWith('.dex') && asBuffer(apk[n]).includes('Lapp/bubei/angui/PickerPlugin;')), '缺少安卓选择器')
    const lib = asBuffer(apk[library])
    bytes.SO = lib.length
    assert(!lib.includes('window_scale'), 'APK 包含桌面命令')
  }
  if (!local) Object.assign(bytes,verifyFrontend(desktop))
  checkPackage(bytes,androidManifest)
}

if (!local && process.env.GITHUB_OUTPUT) {
  for (const [key,path] of Object.entries(files)) appendFileSync(process.env.GITHUB_OUTPUT, key+'='+path+'\n')
}
