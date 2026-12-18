import { ref, computed, onBeforeUnmount } from 'vue'

export function useTips() {
  const tips = ref([])
  const progressTip = ref('')
  let timer = null

  const tipDisplayText = computed(() => {
    if (progressTip.value) return progressTip.value
    return tips.value.map(t => t.message).join(' , ')
  })

  function scheduleDismiss() {
    if (timer || tips.value.length === 0) return
    const { duration } = tips.value[0]
    timer = setTimeout(() => {
      tips.value.shift()
      timer = null
      scheduleDismiss()
    }, duration)
  }

  function showTip(message, duration = 2000) {
    if (message === undefined || message === null) return
    if (Array.isArray(message)) {
      message.forEach(m => showTip(m, duration))
      return
    }
    const text = String(message).trim()
    if (!text) return
    tips.value.push({ message: text, duration })
    scheduleDismiss()
  }

  function setProgressTip(message) {
    progressTip.value = message ? String(message) : ''
  }

  function clearProgressTip() {
    progressTip.value = ''
  }

  function clearTips() {
    tips.value = []
  }

  onBeforeUnmount(() => {
    if (timer) clearTimeout(timer)
  })

  return { tips, progressTip, tipDisplayText, showTip, setProgressTip, clearProgressTip, clearTips }
}
