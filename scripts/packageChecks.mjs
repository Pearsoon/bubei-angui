const sizeLimitsMiB = { ZIP:1.75, Setup:1.6, APK:6.25, EXE:3.2 }
const allowedPermissions = ['android.permission.INTERNET','app.bubei.angui.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION']

export function checkPackage(bytes, androidManifest) {
  console.log('Bytes:', bytes)
  for (const [key,limit] of Object.entries(sizeLimitsMiB)) {
    if (bytes[key] > limit*1048576) console.warn('::warning::'+key+' 超出 '+limit+' MiB 预算')
  }
  if (!androidManifest) return
  for (const permission of androidManifest.permissions) {
    if (!allowedPermissions.includes(permission)) console.warn('::warning::未批准权限：'+permission)
  }
  for (const key of ['allowBackup','usesCleartextTraffic']) {
    if (androidManifest.app[key] === true) console.warn('::warning::'+key+' 开启')
  }
}
