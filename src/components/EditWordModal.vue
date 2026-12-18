<template>
  <div class="edit-modal modal" v-if="word">
    <div class="modal-panel">
      <div class="modal-close" @click="$emit('close')">
        <img src="/assets/img/delete_white.svg" alt="close" />
      </div>
      <div class="modal-header">
        <div class="id">{{ word.id }}</div>
      </div>
      <div class="modal-body">
        <div class="input-item">
          <label for="edit-word">词条</label>
          <textarea ref="wordInputRef" id="edit-word" rows="4" v-model="draft.word" />
        </div>
        <div class="input-item mt-1">
          <label for="edit-code">编码</label>
          <input id="edit-code" type="text" v-model="draft.code" />
        </div>
        <div class="input-item mt-1" v-if="showMeta">
          <label for="edit-priority">权重</label>
          <input id="edit-priority" type="text" v-model="draft.priority" />
        </div>
        <div class="input-item mt-1" v-if="showMeta">
          <label for="edit-note">备注</label>
          <input id="edit-note" type="text" v-model="draft.note" />
        </div>
        <div class="same-code-list">
          <div class="same-code-list-title">
            同编码词条<span v-if="sameCodeWords.length > 0">（{{ sameCodeWords.length }}）</span>
          </div>
          <div v-if="searching" class="same-code-list-empty">正在搜索所有可解析词库...</div>
          <div v-else-if="!draft.code" class="same-code-list-empty">请输入编码</div>
          <div v-else-if="searched && sameCodeWords.length === 0" class="same-code-list-empty unique">编码唯一</div>
          <div v-else-if="sameCodeWords.length > 0" class="same-code-list-body">
            <div class="same-code-list-item" v-for="item in sameCodeWords" :key="item.id">
              <span class="word">{{ item.word }}</span>
              <span class="code">{{ item.code }}</span>
              <span class="origin" :class="{ current: item.fileName === currentFileName }">{{ item.origin }}</span>
              <span class="priority" v-if="item.priority">{{ item.priority }}</span>
              <span class="note" v-if="showMeta && item.note">{{ item.note }}</span>
            </div>
          </div>
        </div>
      </div>
      <div class="modal-footer">
        <div class="btn btn-cyan" @click="generateCode">生成编码</div>
        <div class="btn btn-roseo ml-2" @click="confirm">确定</div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref, reactive, watch, onBeforeUnmount } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { shakeDomFocus } from '../utils/helpers'

const props = defineProps({
  word: { type: Object, default: null },
  currentFileName: { type: String, default: '' },
  fileNameMap: { type: Object, default: () => new Map() },
  showMeta: { type: Boolean, default: true },
})

const emit = defineEmits(['close', 'confirm'])

const wordInputRef = ref(null)
const draft = reactive({ id: 0, word: '', code: '', priority: '', note: '' })
const snapshot = ref(null)
const sameCodeWords = ref([])
const searching = ref(false)
const searched = ref(false)
let debounceTimer = null

async function searchSameCode(code) {
  if (!code) {
    sameCodeWords.value = []
    searching.value = false
    searched.value = true
    return
  }
  searching.value = true
  searched.value = false
  try {
    const results = await invoke('search_same_code_all', { code })
    if (code !== draft.code) return
    const snap = snapshot.value
    sameCodeWords.value = (results || [])
      .filter(item => {
        if (!snap) return true
        return !(item.fileName === snap.fileName && item.word === snap.word && item.code === snap.code)
      })
      .map(item => ({
        ...item,
        origin: props.fileNameMap.get(item.fileName) || (item.fileName === props.currentFileName ? '当前码表' : item.origin),
      }))
  } catch {
    sameCodeWords.value = []
  } finally {
    searching.value = false
    searched.value = true
  }
}

watch(
  () => props.word,
  (w) => {
    if (debounceTimer) clearTimeout(debounceTimer)
    if (!w) {
      snapshot.value = null
      sameCodeWords.value = []
      searching.value = false
      searched.value = false
      return
    }
    draft.id = w.id
    draft.word = w.word || ''
    draft.code = w.code || ''
    draft.priority = w.priority || ''
    draft.note = w.note || ''
    snapshot.value = { fileName: props.currentFileName, word: w.word, code: w.code }
    searchSameCode(draft.code)
  },
  { immediate: true }
)

watch(
  () => draft.code,
  (newCode, oldCode) => {
    if (!props.word || oldCode === undefined) return
    if (debounceTimer) clearTimeout(debounceTimer)
    debounceTimer = setTimeout(() => searchSameCode(newCode), 250)
  }
)

async function generateCode() {
  if (!draft.word) {
    shakeDomFocus(wordInputRef.value)
    return
  }
  draft.code = await invoke('decode_word_cmd', { word: draft.word })
}

function confirm() {
  emit('confirm', { ...draft })
}

onBeforeUnmount(() => {
  if (debounceTimer) clearTimeout(debounceTimer)
})
</script>
