import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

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

// LTO folds functions. Credit only recognizable namespaces, never whole object files.
export function nativeSizes(path, windows) {
  const symbols = new Map()
  let text = windows
  for (const line of readFileSync(path, 'utf8').split('\n')) {
    if (windows) {
      const hit = line.match(/^\s+0001:([0-9a-f]+)\s+(\S+)\s+[0-9a-f]+\s+f\b/i)
      if (hit) symbols.set(parseInt(hit[1], 16), [hit[2]])
    } else {
      const hit = line.match(/^\s*([\da-f]+)\s+[\da-f]+\s+([\da-f]+)\s+\d+\s+(.+)$/i)
      if (!hit) continue
      const name = hit[3].trim()
      if (/^\.\S+$/.test(name)) text = name === '.text'
      else if (text && hit[2] !== '0' && !name.includes(':(') && !name.startsWith('$'))
        symbols.set(parseInt(hit[1], 16), [name, parseInt(hit[2], 16)])
    }
  }
  const sorted = [...symbols.keys()].sort((a,b) => a-b)
  const sizes = {}
  for (let i = 0; i < sorted.length; i++) {
    const address = sorted[i]
    const [name, size] = symbols.get(address)
    const span = (sorted[i+1] ?? address + (size || 0)) - address
    const bytes = Math.min(size ?? span, span)
    if (!bytes) continue
    const encoded = name.match(/^_?ZN(\d+)(\w+)/) || name.match(/^_?R.*?C(?:s[0-9a-zA-Z]+_)?(\d+)_?(\w+)/)
    const crate = encoded ? encoded[2].slice(0,Number(encoded[1])) : name.match(/^<?([a-zA-Z_]\w*)::/)?.[1]
    const key = /^_?sqlite3/.test(name) ? 'SQLite' : crate || '未归属'
    sizes[key] = (sizes[key] || 0) + bytes
  }
  return sizes
}
