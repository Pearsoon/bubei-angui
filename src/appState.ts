import { invoke, isTauri } from '@tauri-apps/api/core'
import { ref } from 'vue'

export const error = ref('')
export const scale = ref<number | null>(null)
export const autoNext = ref(false)
export const shuffleChoices = ref(false)
export const maxDelay = 3
export const autoNextDelay = ref(0.8)
type Preferences = [autoNext: boolean, delayTenths: number, scale: number, shuffleChoices: boolean]
let savedScale = 100
let settingsLoaded = false
let savingSettings = false
let pendingSettings: Preferences | undefined

// Each portable copy has its own SQLite file. Read the old WebView keys only once.
function legacySettings(): Preferences {
  try {
    const delaySeconds = Number(localStorage.getItem('autoNextDelay') ?? 0.8)
    const percent = import.meta.env.DESKTOP ? Number(localStorage.getItem('scale')) : 100
    return [
      localStorage.getItem('autoNext') === 'true',
      Number.isFinite(delaySeconds) && delaySeconds >= 0 ? Math.round(Math.min(delaySeconds, maxDelay) * 10) : 8,
      Number.isSafeInteger(percent) && percent > 0 ? Math.min(150, percent) : 100,
      false,
    ]
  } catch { return [false, 8, 100, false] }
}
export async function initSettings() {
  if (!isTauri()) return
  try {
    const stored = await invoke<Preferences | null>('preferences', { value: null })
    const [autoNextEnabled, delayTenths, scalePercent, shuffle] = stored ?? legacySettings()
    shuffleChoices.value = shuffle
    autoNext.value = autoNextEnabled
    autoNextDelay.value = delayTenths / 10
    savedScale = scalePercent
    settingsLoaded = true
    if (!stored) saveSettings()
  } catch { error.value = '读取设置失败，本次使用默认设置' }
}
export async function saveSettings() {
  if (!settingsLoaded) return
  pendingSettings = [autoNext.value, Math.round(autoNextDelay.value * 10), savedScale, shuffleChoices.value]
  if (savingSettings) return
  savingSettings = true
  while (pendingSettings) {
    const value: Preferences = pendingSettings
    pendingSettings = undefined
    try { await invoke('preferences', { value }) }
    catch { if (!pendingSettings) error.value = '设置仅在本次使用中生效' }
  }
  savingSettings = false
}
export function toggleAutoNext() {
  autoNext.value = !autoNext.value
  saveSettings()
}
export async function resize(percent = savedScale) {
  try {
    const initial = scale.value === null
    scale.value = await invoke<number>('window_scale', { percent, initial })
    if (!initial && scale.value !== savedScale) {
      savedScale = scale.value
      saveSettings()
    }
    document.documentElement.style.fontSize = (16 * scale.value / 100) + 'px'
  } catch { error.value = '窗口调整失败' }
}
