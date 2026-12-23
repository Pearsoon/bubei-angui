import { existsSync, readFileSync, writeFileSync, mkdirSync, cpSync, copyFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { execFileSync } from 'node:child_process'
import { homedir } from 'node:os'
import { createHash } from 'node:crypto'

const env = process.env
const win = process.platform === 'win32'
const key = join(homedir(), '.bubei-angui', 'release.p12')
const password = join(homedir(), '.bubei-angui', 'release.pass')
const alias = 'bubei-angui'
if (!existsSync(key) || !existsSync(password)) throw new Error('Missing Android release key or password in ~/.bubei-angui/')
const cert = execFileSync('keytool', ['-exportcert','-alias',alias,'-keystore',key,'-storepass:file',password])
if (createHash('sha256').update(cert).digest('hex') !== '5b142f4d944810bae22316ed7095b0c2b8f55fcb9bb93fa4248ba52daf462fe7')
  throw new Error('Unexpected Android signing certificate')
if (!env.ANDROID_HOME) throw new Error('Set ANDROID_HOME to the Android SDK directory.')
const run = (exe, ...args) => execFileSync(exe, args, {stdio:'inherit'})
const tauri = (...args) => run(process.execPath, 'node_modules/@tauri-apps/cli/tauri.js', 'android', ...args)
const root = 'src-tauri/gen/android'
const gradle = join(root,'app/build.gradle.kts')
if (!existsSync(gradle)) tauri('init','--ci','--skip-targets-install')
const read = file => readFileSync(file,'utf8')
const update = (file, content) => {
  if (content !== read(file)) writeFileSync(file, content)
}
let build = read(gradle).replace(/(compileSdk|targetSdk) = \d+/g,'$1 = 36')
// Keep default resources and the locales used by this Chinese-language app.
if (!build.includes('resourceConfigurations')) {
  build = build.replace('defaultConfig {', 'defaultConfig {\n        resourceConfigurations += listOf("zh", "en")')
}
if (!build.includes('isShrinkResources')) {
  build = build.replace('isMinifyEnabled = true', 'isMinifyEnabled = true\n            isShrinkResources = true')
}
// The second build changes packaging only; the regular APK remains the default.
build = build.replace(/\n    packaging\.jniLibs\.useLegacyPackaging = true/g,'')
const props = join(root,'gradle.properties')
if (win && !read(props).includes('android.overridePathCheck=true')) {
  update(props, read(props)+'\nandroid.overridePathCheck=true\n')
}
const res = join(root,'app/src/main/res')
cpSync('src-tauri/android', join(root,'app/src/release'), {recursive:true})
copyFileSync('src-tauri/PickerPlugin.kt', join(root,'app/src/main/java/PickerPlugin.kt'))
// API 26+ uses the adaptive icon. Tauri init also emits legacy density bitmaps.
for (const density of ['mdpi','hdpi','xhdpi','xxhdpi','xxxhdpi']) {
  for (const name of ['ic_launcher','ic_launcher_round','ic_launcher_foreground'])
    rmSync(join(res,'mipmap-'+density,name+'.png'), {force:true})
}
cpSync('src-tauri/icons/android', res, {recursive:true})
const icon = join(res,'mipmap-anydpi-v26/ic_launcher.xml')
copyFileSync(icon, join(res,'mipmap-anydpi-v26/ic_launcher_round.xml'))

const apk = join(root,'app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk')
const version = JSON.parse(read('package.json')).version
mkdirSync('release',{recursive:true})
const output = 'release/不背安规-'+version+'-android-arm64'
const sign = (...args) => run('java','-jar',join(env.ANDROID_HOME,'build-tools/36.0.0/lib/apksigner.jar'),...args)
function pack(file) {
  tauri('build','--apk','--target','aarch64','--ci')
  sign('sign','--ks',key,'--ks-key-alias',alias,'--ks-pass','file:'+password,
    '--v1-signing-enabled','false','--v4-signing-enabled','false','--out',file,apk)
  sign('verify','--verbose',file)
  console.log(file)
}
update(gradle, build)
pack(output+'.apk')
if (env.BUBEI_COMPARE_APK === '1') {
  try {
    update(gradle, build.replace('android {','android {\n    packaging.jniLibs.useLegacyPackaging = true'))
    pack(output+'-compressed.apk')
  } finally { update(gradle, build) }
}
