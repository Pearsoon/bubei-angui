import assert from 'node:assert/strict'

// Raw sizes on disk, including PE section alignment.
export function sections(exe) {
  const pe = exe.readUInt32LE(60)
  assert.equal(exe.readUInt32LE(pe), 0x4550)
  const start = pe + 24 + exe.readUInt16LE(pe + 20)
  const result = {}
  for (let i = 0; i < exe.readUInt16LE(pe + 6); i++) {
    const p = start + i * 40
    const name = exe.toString('ascii', p, p + 8).replace(/\0/g, '')
    if (['.text', '.rdata', '.rsrc'].includes(name)) result[name] = exe.readUInt32LE(p + 16)
  }
  return result
}

// Read only the string pool and start tags of the packaged binary AndroidManifest.
export function manifest(bytes) {
  const b = Buffer.from(bytes)
  const u = i => b.readUInt32LE(i), w = i => b.readUInt16LE(i)
  const strings = [], permissions = new Set(), app = {}
  assert.equal(w(0), 3)
  for (let p = w(2); p < b.length; p += u(p + 4)) {
    assert(u(p + 4) >= 8 && p + u(p + 4) <= b.length, 'Manifest chunk')
    if (w(p) === 1) {
      for (let i = 0; i < u(p + 8); i++) {
        let j = p + u(p + 20) + u(p + w(p + 2) + i * 4)
        if (u(p + 16) & 256) {
          const length = () => {
            const n = b.readUInt8(j++)
            return n & 128 ? (n & 127) * 256 + b.readUInt8(j++) : n
          }
          length()
          const size = length()
          strings.push(b.toString('utf8', j, j + size))
        } else {
          let size = w(j)
          j += 2
          if (size & 32768) { size = (size & 32767) * 65536 + w(j); j += 2 }
          strings.push(b.toString('utf16le', j, j + size * 2))
        }
      }
    }
    if (w(p) !== 258) continue
    const tag = strings[u(p + 20)]
    if (tag !== 'application' && !tag.startsWith('uses-permission')) continue
    for (let i = 0; i < w(p + 28); i++) {
      const j = p + 16 + w(p + 24) + i * w(p + 26)
      const key = strings[u(j + 4)], value = u(j + 16)
      if (tag === 'application') {
        if (['allowBackup', 'extractNativeLibs', 'usesCleartextTraffic'].includes(key))
          app[key] = b[j + 15] === 18 ? Boolean(value) : '资源引用'
        if (['dataExtractionRules', 'fullBackupContent'].includes(key)) app[key] = '已声明'
      } else if (key === 'name') {
        assert.equal(b[j + 15], 3)
        permissions.add(strings[value])
      }
    }
  }
  assert(strings.includes('application'), 'APK Manifest 缺失')
  return { permissions: [...permissions].sort(), app }
}
