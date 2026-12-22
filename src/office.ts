import { invoke } from '@tauri-apps/api/core'
import type { Source } from './importer'

// Android's Tauri bridge only accepts JSON; avoid a JS number array per byte.
export async function readOffice(file: File, word: boolean): Promise<Source> {
  const data = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = reader.onabort = () => reject(new Error('文件读取失败'))
    reader.onload = () => resolve(String(reader.result).split(',', 2)[1])
    reader.readAsDataURL(file)
  })
  const source = await invoke<Source>('parse_office', { data, word })
  if (word) {
    source.text = source.text.replace(/\x13[^\x13\x14\x15]*\x14/g, '')
      .replace(/[\x13-\x15]/g, '').replace(/[\x07\x0b\x0c]/g, '\n')
  }
  return source
}
