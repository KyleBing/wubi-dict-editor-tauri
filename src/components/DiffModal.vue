<template>
  <div class="sync-diff-modal modal" v-if="visible && summary">
    <div class="modal-panel sync-diff-panel">
      <div class="modal-close" @click="$emit('close')">
        <img src="/assets/img/delete_white.svg" alt="close" />
      </div>
      <div class="modal-header">
        <div class="id">
          {{ title }}
          <span v-if="summary.elapsedMs !== undefined" style="font-weight: normal; font-size: 12px; opacity: 0.7; margin-left: 8px;">
            用时 {{ summary.elapsedMs }} ms
          </span>
        </div>
      </div>
      <div class="modal-body">
        <div class="sync-diff-summary">
          <div class="sync-diff-summary-item">
            <div class="label">{{ leftLabel }}</div>
            <div class="value">{{ summary.localCount }} 条</div>
          </div>
          <div class="sync-diff-summary-item">
            <div class="label">{{ rightLabel }}</div>
            <div class="value" v-if="summary.hasRemote">{{ summary.remoteCount }} 条</div>
            <div class="value muted" v-else>无备份</div>
          </div>
          <div class="sync-diff-summary-item">
            <div class="label">相同</div>
            <div class="value">{{ summary.sameCount }} 条</div>
          </div>
        </div>

        <div class="sync-diff-tabs radio-list">
          <div :class="['radio-list-item', { active: tab === 'onlyLocal' }]" @click="switchTab('onlyLocal')">
            仅{{ leftLabel }} {{ summary.onlyLocalCount }}
          </div>
          <div :class="['radio-list-item', { active: tab === 'onlyRemote' }]" @click="switchTab('onlyRemote')">
            仅{{ rightLabel }} {{ summary.onlyRemoteCount }}
          </div>
          <div :class="['radio-list-item', { active: tab === 'changed' }]" @click="switchTab('changed')">
            内容不同 {{ summary.changedCount }}
          </div>
        </div>

        <div class="sync-diff-list" v-if="items.length > 0">
          <template v-if="tab !== 'changed'">
            <div class="sync-diff-list-item" v-for="(item, index) in items" :key="item.key + '-' + index">
              <span class="word">{{ item.word }}</span>
              <span class="code">{{ item.code }}</span>
              <span class="group" v-if="item.groupName">{{ item.groupName }}</span>
              <span class="meta" v-if="item.priority || item.note">{{ item.priority }} {{ item.note }}</span>
            </div>
          </template>
          <template v-else>
            <div class="sync-diff-list-item changed" v-for="(pair, index) in items" :key="pair.local.key + '-c-' + index">
              <div class="side local">
                <span class="tag">{{ leftLabel }}</span>
                <span class="word">{{ pair.local.word }}</span>
                <span class="code">{{ pair.local.code }}</span>
                <span class="meta">{{ pair.local.priority }} {{ pair.local.note }}</span>
              </div>
              <div class="side remote">
                <span class="tag">{{ rightLabel }}</span>
                <span class="word">{{ pair.remote.word }}</span>
                <span class="code">{{ pair.remote.code }}</span>
                <span class="meta">{{ pair.remote.priority }} {{ pair.remote.note }}</span>
              </div>
            </div>
          </template>
          <div class="sync-diff-remain" v-if="remain > 0" style="display:flex; justify-content:center; align-items:center; gap:10px;">
            <span>还有 {{ remain }} 条未展示</span>
            <div class="btn btn-sm btn-alt-primary" @click="loadMore">加载更多</div>
          </div>
        </div>

        <div class="sync-diff-empty" v-else>
          <template v-if="summary.isIdentical">两份词库完全一致</template>
          <template v-else-if="!summary.hasRemote">云端尚无该文件备份，可将本地上传</template>
          <template v-else>此分类无差异</template>
        </div>
      </div>

      <div class="modal-footer sync-diff-actions">
        <slot name="actions" :tab="tab" />
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref, computed, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'

const PAGE = 100

const props = defineProps({
  visible: { type: Boolean, default: false },
  summary: { type: Object, default: null },
  source: { type: String, default: 'sync' },
  title: { type: String, default: '线上 / 线下差异' },
  leftLabel: { type: String, default: '本地' },
  rightLabel: { type: String, default: '云端' },
})

defineEmits(['close'])

const tab = ref('onlyLocal')
const items = ref([])

const currentTotal = computed(() => {
  if (!props.summary) return 0
  if (tab.value === 'onlyLocal') return props.summary.onlyLocalCount
  if (tab.value === 'onlyRemote') return props.summary.onlyRemoteCount
  return props.summary.changedCount
})

const remain = computed(() => Math.max(0, currentTotal.value - items.value.length))

async function loadReset() {
  items.value = []
  if (!props.visible || !props.summary) return
  const rows = await invoke('get_diff_slice', {
    source: props.source,
    tab: tab.value,
    offset: 0,
    limit: PAGE,
  })
  items.value = rows || []
}

async function loadMore() {
  const rows = await invoke('get_diff_slice', {
    source: props.source,
    tab: tab.value,
    offset: items.value.length,
    limit: PAGE,
  })
  if (rows && rows.length) {
    items.value = items.value.concat(rows)
  }
}

function switchTab(next) {
  tab.value = next
  loadReset()
}

watch(
  () => [props.visible, props.summary],
  ([vis, sum]) => {
    if (vis && sum) {
      if (sum.onlyLocalCount > 0) tab.value = 'onlyLocal'
      else if (sum.onlyRemoteCount > 0) tab.value = 'onlyRemote'
      else if (sum.changedCount > 0) tab.value = 'changed'
      else tab.value = 'onlyLocal'
      loadReset()
    }
  },
  { immediate: true }
)
</script>
