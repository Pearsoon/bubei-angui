import type { Source } from './importer'

// Matches office::read. Decode each field separately to preserve embedded
// tabs, line breaks, BOMs and empty cells without escaping the whole sheet.
export function unpack(buffer: ArrayBuffer) {
  const view = new DataView(buffer)
  const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
  let pos = 0
  function count() {
    const n = view.getUint32(pos, true)
    pos += 4
    return n
  }
  function field() {
    const n = count()
    const start = pos
    pos += n
    return n ? decoder.decode(new Uint8Array(buffer, start, n)) : ''
  }
  const name = field()
  const tag = view.getUint8(pos++)
  if (tag === 0) return { name, bytes: new Uint8Array(buffer, pos) }
  if (tag !== 1) throw Error('文档数据异常')
  const text = field().replace(/\x13[^\x13\x14\x15]*\x14/g, '')
    .replace(/[\x13-\x15]/g, '').replace(/[\x07\x0b\x0c]/g, '\n')
  const source: Source = { text, notice: field(), tables: [] }
  while (pos < buffer.byteLength) {
    const sheet = field()
    const header = JSON.parse(field())
    const rows: string[][] = []
    for (let r = count(); r > 0; r--) {
      const row: string[] = []
      for (let c = count(); c > 0; c--) row.push(field())
      rows.push(row)
    }
    source.tables.push({ name: sheet, rows, header })
  }
  return { name, source }
}
