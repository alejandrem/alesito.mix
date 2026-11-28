<script setup lang="ts">
defineProps<{
  tone: 'info' | 'error'
  title: string
  message: string
  retrying?: boolean
}>()

const emit = defineEmits<{
  retry: []
}>()
</script>

<template>
  <div class="startup-notice" :class="`is-${tone}`" role="alert" aria-live="assertive">
    <div class="startup-notice-copy">
      <strong>{{ title }}</strong>
      <p>{{ message }}</p>
    </div>
    <button
      v-if="tone === 'error'"
      class="startup-notice-retry"
      type="button"
      :disabled="retrying"
      @click="emit('retry')"
    >
      {{ retrying ? 'Reintentando…' : 'Reintentar' }}
    </button>
  </div>
</template>
