import test from 'node:test'
import assert from 'node:assert/strict'
import { checkPackage } from '../scripts/packageChecks.mjs'

test('只对超预算、额外权限和不安全设置告警', t => {
  const warn = t.mock.method(console,'warn',()=>{})
  checkPackage({ ZIP:1, Setup:1 })
  checkPackage({ APK:6.25*1048576 }, { permissions:['android.permission.INTERNET'], app:{allowBackup:false} })
  assert.equal(warn.mock.callCount(),0)
  checkPackage({ APK:7*1048576 }, { permissions:['android.permission.CAMERA'], app:{usesCleartextTraffic:true} })
  assert.equal(warn.mock.callCount(),3)
})
