import { defineStore } from 'pinia'
import { ref } from 'vue'

export type NotificationTone = 'error' | 'warning' | 'info' | 'success'

export interface AppNotification {
  id: string
  tone: NotificationTone
  title: string
  message: string
  detail?: string
  errorId?: string
  createdAt: number
  read: boolean
}

function uid(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID()
  return `${Date.now()}-${Math.random().toString(16).slice(2)}`
}

export const useNotificationsStore = defineStore('notifications', () => {
  const items = ref<AppNotification[]>([])
  const trayOpen = ref(false)

  function push(input: Omit<AppNotification, 'id' | 'createdAt' | 'read'> & { id?: string }) {
    const entry: AppNotification = {
      id: input.id ?? uid(),
      tone: input.tone,
      title: input.title,
      message: input.message,
      detail: input.detail,
      errorId: input.errorId,
      createdAt: Date.now(),
      read: false,
    }
    items.value = [entry, ...items.value].slice(0, 100)
    return entry.id
  }

  function dismiss(id: string) {
    items.value = items.value.filter((n) => n.id !== id)
  }

  function markAllRead() {
    items.value = items.value.map((n) => ({ ...n, read: true }))
  }

  function toggleTray() {
    trayOpen.value = !trayOpen.value
    if (trayOpen.value) markAllRead()
  }

  function closeTray() {
    trayOpen.value = false
  }

  return { items, trayOpen, push, dismiss, markAllRead, toggleTray, closeTray }
})
