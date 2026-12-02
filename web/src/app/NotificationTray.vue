<script setup lang="ts">
import { computed } from 'vue'
import { useNotificationsStore, type AppNotification } from '../stores/notifications'

const store = useNotificationsStore()
const unreadCount = computed(() => store.items.filter((n) => !n.read).length)

function toneLabel(tone: AppNotification['tone']) {
  if (tone === 'error') return 'Error'
  if (tone === 'warning') return 'Aviso'
  if (tone === 'success') return 'Listo'
  return 'Info'
}

function formatTime(ts: number) {
  try {
    return new Date(ts).toLocaleTimeString()
  } catch {
    return ''
  }
}
</script>

<template>
  <div class="notif-root">
    <button
      class="notif-bell"
      type="button"
      aria-label="Abrir bandeja de notificaciones"
      :aria-expanded="store.trayOpen"
      @click="store.toggleTray()"
    >
      <svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8">
        <path d="M15 17h5l-1.4-1.4A2 2 0 0 1 18 14.2V11a6 6 0 1 0-12 0v3.2a2 2 0 0 1-.6 1.4L4 17h5m6 0a3 3 0 0 1-6 0m6 0H9" stroke-linecap="round" stroke-linejoin="round"/>
      </svg>
      <span v-if="unreadCount > 0" class="notif-badge">{{ unreadCount > 99 ? '99+' : unreadCount }}</span>
    </button>

    <aside v-if="store.trayOpen" class="notif-tray" role="dialog" aria-label="Notificaciones">
      <header class="notif-tray-header">
        <strong>Notificaciones</strong>
        <button class="notif-close-tray" type="button" @click="store.closeTray()">Cerrar</button>
      </header>

      <p v-if="store.items.length === 0" class="notif-empty">No hay notificaciones.</p>

      <ul v-else class="notif-list">
        <li v-for="n in store.items" :key="n.id" class="notif-item" :class="`is-${n.tone}`">
          <div class="notif-item-head">
            <span class="notif-tone">{{ toneLabel(n.tone) }}</span>
            <span class="notif-time">{{ formatTime(n.createdAt) }}</span>
            <button class="notif-dismiss" type="button" aria-label="Cerrar notificación" @click="store.dismiss(n.id)">×</button>
          </div>
          <p class="notif-title">{{ n.title }}</p>
          <p class="notif-message">{{ n.message }}</p>
          <p v-if="n.errorId" class="notif-meta">ID: <code>{{ n.errorId }}</code></p>
          <details v-if="n.detail" class="notif-detail">
            <summary>Detalle técnico</summary>
            <pre>{{ n.detail }}</pre>
          </details>
        </li>
      </ul>
    </aside>
  </div>
</template>
