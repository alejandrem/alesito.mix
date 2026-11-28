<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import LandingPage from './LandingPage.vue'
import DashboardPage from './DashboardPage.vue'
import StartupNotice from './StartupNotice.vue'
import { getHealth } from '../api/client'

type BackendState = 'checking' | 'ready' | 'degraded' | 'offline'

const isDark = ref(false)
const showDashboard = ref(false)

const backendState = ref<BackendState>('checking')
const backendMessage = ref('')
const backendError = ref('')
const retrying = ref(false)
const showCheckingNotice = ref(false)
const MAX_ATTEMPTS = 20

type TauriInternals = {
  invoke: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>
}

function tauriInvoke<T>(cmd: string): Promise<T | null> {
  const internals = (window as unknown as { __TAURI_INTERNALS__?: TauriInternals }).__TAURI_INTERNALS__
  if (!internals?.invoke) return Promise.resolve(null)
  return internals.invoke<T>(cmd).catch(() => null)
}

let healthTimer: number | undefined
let checkingTimer: number | undefined
let attempts = 0

const notice = computed(() => {
  if (backendState.value === 'degraded') {
    return {
      tone: 'error' as const,
      title: 'El motor de transcripción no está disponible',
      message: backendMessage.value,
    }
  }
  if (backendState.value === 'offline') {
    return {
      tone: 'error' as const,
      title: 'No se pudo conectar con el motor local',
      message: backendMessage.value,
    }
  }
  if (backendState.value === 'checking' && showCheckingNotice.value) {
    return {
      tone: 'info' as const,
      title: 'Iniciando el motor local…',
      message: 'La primera vez puede tardar unos segundos mientras se carga el modelo.',
    }
  }
  return null
})

function clearTimers() {
  if (healthTimer) window.clearTimeout(healthTimer)
  if (checkingTimer) window.clearTimeout(checkingTimer)
  healthTimer = undefined
  checkingTimer = undefined
}

async function checkHealth(isRetry = false) {
  if (healthTimer) window.clearTimeout(healthTimer)
  if (isRetry) {
    attempts = 0
    retrying.value = true
    backendState.value = 'checking'
    backendMessage.value = ''
    backendError.value = ''
    showCheckingNotice.value = true
    // En Tauri, "Reintentar" también vuelve a levantar el backend si falló.
    await tauriInvoke('retry_backend')
  }

  try {
    const health = await getHealth()
    attempts = 0
    retrying.value = false
    showCheckingNotice.value = false
    if (health.model_loaded === false) {
      backendState.value = 'degraded'
      backendMessage.value =
        health.startup_error ||
        'El modelo Basic Pitch no está cargado. Revisa MODEL_DIR o descarga el modelo de nuevo.'
      return
    }
    backendState.value = 'ready'
    backendMessage.value = ''
    backendError.value = ''
    void tauriInvoke('backend_ok')
  } catch {
    retrying.value = false
    attempts += 1
    // Si ya conocemos el motivo exacto (evento o comando de Tauri), no lo
    // tapamos con el mensaje genérico de "iniciando".
    if (backendError.value) {
      backendState.value = 'offline'
      backendMessage.value = backendError.value
    }
    if (attempts >= MAX_ATTEMPTS) {
      if (!backendError.value) {
        backendState.value = 'offline'
        backendMessage.value =
          'No se pudo conectar con el motor local en 127.0.0.1:3000. Revisa el registro de la app e inténtalo de nuevo.'
      }
      return
    }
    if (!backendError.value) backendState.value = 'checking'
    healthTimer = window.setTimeout(() => void checkHealth(), 800)
  }
}

function onBackendError(event: Event) {
  const detail = (event as CustomEvent).detail
  if (typeof detail !== 'string' || !detail) return
  // Si el motor ya responde (por ejemplo, otra instancia está sirviendo en el
  // puerto), ignoramos el aviso tardío en vez de guardar un error obsoleto.
  if (backendState.value === 'ready') return
  backendError.value = detail
  backendState.value = 'offline'
  backendMessage.value = detail
}

function selectTheme(dark: boolean) {
  isDark.value = dark
  document.documentElement.dataset.theme = dark ? 'dark' : 'light'
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', dark ? '#111111' : '#ffffff')
}

onMounted(() => {
  const injected = (window as unknown as { __ALESITO_BACKEND_ERROR__?: string }).__ALESITO_BACKEND_ERROR__
  if (typeof injected === 'string' && injected) {
    backendError.value = injected
  }
  window.addEventListener('alesito-backend-error', onBackendError)
  // El evento de error puede llegar antes de que el webview monte; el comando
  // devuelve el último error persistido para no perder el motivo real.
  void tauriInvoke<string | null>('startup_error').then((error) => {
    if (typeof error === 'string' && error) backendError.value = error
  })
  checkingTimer = window.setTimeout(() => {
    if (backendState.value === 'checking') showCheckingNotice.value = true
  }, 1800)
  void checkHealth()
})

onBeforeUnmount(() => {
  clearTimers()
  window.removeEventListener('alesito-backend-error', onBackendError)
})
</script>

<template>
  <div class="page-shell" :class="showDashboard ? 'dashboard-shell' : 'landing-shell'">
    <StartupNotice
      v-if="notice"
      :tone="notice.tone"
      :title="notice.title"
      :message="notice.message"
      :retrying="retrying"
      @retry="checkHealth(true)"
    />
    <LandingPage
      v-if="!showDashboard"
      :is-dark="isDark"
      @update:is-dark="selectTheme"
      @continue="showDashboard = true"
    />
    <DashboardPage v-else />
  </div>
</template>
