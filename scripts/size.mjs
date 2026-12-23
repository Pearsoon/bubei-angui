const budgets = { ZIP:1.75, Setup:1.6, APK:6.25, EXE:3.2 }
const allowed = ['android.permission.INTERNET','app.bubei.angui.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION']

export function checkSizes(bytes, privacy) {
  console.log('Bytes:', bytes)
  for (const [key,limit] of Object.entries(budgets)) {
    if (bytes[key] > limit*1048576) console.warn('::warning::'+key+' 超出 '+limit+' MiB 预算')
  }
  if (!privacy) return
  for (const permission of privacy.permissions) {
    if (!allowed.includes(permission)) console.warn('::warning::未批准权限：'+permission)
  }
  for (const key of ['allowBackup','usesCleartextTraffic']) {
    if (privacy.app[key] === true) console.warn('::warning::'+key+' 开启')
  }
}
