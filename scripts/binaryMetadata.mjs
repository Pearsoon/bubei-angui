import assert from 'node:assert/strict'

// Raw sizes on disk, including PE section alignment.
export function readPeSectionSizes(exe) {
  const peOffset = exe.readUInt32LE(60)
  assert.equal(exe.readUInt32LE(peOffset), 0x4550)
  const sectionTable = peOffset + 24 + exe.readUInt16LE(peOffset + 20)
  const result = {}
  for (let i = 0; i < exe.readUInt16LE(peOffset + 6); i++) {
    const sectionOffset = sectionTable + i * 40
    const name = exe.toString('ascii', sectionOffset, sectionOffset + 8).replace(/\0/g, '')
    if (['.text', '.rdata', '.rsrc'].includes(name)) result[name] = exe.readUInt32LE(sectionOffset + 16)
  }
  return result
}

// Read only the string pool and start tags of the packaged binary AndroidManifest.
export function readAndroidManifest(bytes) {
  const buffer = Buffer.from(bytes)
  const readU32 = i => buffer.readUInt32LE(i), readU16 = i => buffer.readUInt16LE(i)
  const strings = [], permissions = new Set(), app = {}
  assert.equal(readU16(0), 3)
  for (let chunk = readU16(2); chunk < buffer.length; chunk += readU32(chunk + 4)) {
    assert(readU32(chunk + 4) >= 8 && chunk + readU32(chunk + 4) <= buffer.length, 'Manifest chunk')
    if (readU16(chunk) === 1) {
      for (let i = 0; i < readU32(chunk + 8); i++) {
        let cursor = chunk + readU32(chunk + 20) + readU32(chunk + readU16(chunk + 2) + i * 4)
        if (readU32(chunk + 16) & 256) {
          const readLength = () => {
            const n = buffer.readUInt8(cursor++)
            return n & 128 ? (n & 127) * 256 + buffer.readUInt8(cursor++) : n
          }
          readLength()
          const size = readLength()
          strings.push(buffer.toString('utf8', cursor, cursor + size))
        } else {
          let size = readU16(cursor)
          cursor += 2
          if (size & 32768) { size = (size & 32767) * 65536 + readU16(cursor); cursor += 2 }
          strings.push(buffer.toString('utf16le', cursor, cursor + size * 2))
        }
      }
    }
    if (readU16(chunk) !== 258) continue
    const tag = strings[readU32(chunk + 20)]
    if (tag !== 'application' && !tag.startsWith('uses-permission')) continue
    for (let i = 0; i < readU16(chunk + 28); i++) {
      const attribute = chunk + 16 + readU16(chunk + 24) + i * readU16(chunk + 26)
      const key = strings[readU32(attribute + 4)], value = readU32(attribute + 16)
      if (tag === 'application') {
        if (['allowBackup', 'extractNativeLibs', 'usesCleartextTraffic'].includes(key))
          app[key] = buffer[attribute + 15] === 18 ? Boolean(value) : '资源引用'
        if (['dataExtractionRules', 'fullBackupContent'].includes(key)) app[key] = '已声明'
      } else if (key === 'name') {
        assert.equal(buffer[attribute + 15], 3)
        permissions.add(strings[value])
      }
    }
  }
  assert(strings.includes('application'), 'APK Manifest 缺失')
  return { permissions: [...permissions].sort(), app }
}
