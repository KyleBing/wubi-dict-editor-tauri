<template>
  <EditWordModal
      :word="wordEditing"
      :current-file-name="meta.fileName"
      :show-meta="false"
      @close="wordEditing = null"
      @confirm="confirmEditWord"
    />

    <DiffModal
      :visible="diffVisible"
      :summary="diffSummary"
      source="tool"
      :title="`双词库比对：${meta.fileName} ↔ ${compareFileName}`"
      left-label="当前表"
      right-label="对比表"
      @close="diffVisible = false"
    >
      <template #actions="{ tab }">
        <div class="btn btn-green" @click="exportDiffTab(tab)">导出当前分类 (.txt)</div>
        <div class="btn btn-primary" @click="diffVisible = false">关闭</div>
      </template>
    </DiffModal>

    <!-- 搜索框 -->
    <div class="search-bar">
      <div class="dropdown">
        <div
          class="dropdown-link btn btn-blue"
          v-show="meta.selectedCount > 0"
          @click.capture="showDropdown = !showDropdown"
        >移动到...</div>
        <div class="dropdown-body" v-show="showDropdown">
          <div class="file-list shadow" v-if="moveTargetFileList.length > 0">
            <div
              v-for="(file, fileIndex) in moveTargetFileList"
              :key="file.path"
              :class="['file-list-item', { active: fileIndex === dropdownActiveFileIndex }]"
              @click="setDropdownActiveIndex(fileIndex)"
            >
              <div>{{ file.name }}</div>
            </div>
          </div>
          <div class="file-list shadow" v-if="targetDict && targetDict.isGroupMode">
            <div
              v-for="(group, index) in targetDict.groups"
              :key="group.id"
              :class="['file-list-item', { active: index === dropdownActiveGroupIndex }]"
              @click="dropdownActiveGroupIndex = index"
            >
              <div>{{ group.groupName }}</div>
            </div>
          </div>
          <div class="btn btn-blue shadow ml-1" v-if="canConfirmMove" @click="moveWordsToTargetDict">确定</div>
        </div>
      </div>

      <div class="input-item">
        <input class="word" ref="domInputWord" @keyup.enter="enterKeyPressed" v-model="word" type="text" placeholder="词条" />
        <div @click="word = ''" v-show="word" class="btn-clear">
          <img src="/assets/img/delete_white.svg" alt="clear" />
        </div>
      </div>
      <div class="input-item">
        <input class="code" ref="domInputCode" @keyup.enter="enterKeyPressed" v-model="code" type="text" placeholder="编码" />
        <div @click="code = ''" v-show="code" class="btn-clear">
          <img src="/assets/img/delete_white.svg" alt="clear" />
        </div>
      </div>
      <div class="btn btn-primary" @click="addNewWord">添加</div>
      <div class="btn btn-primary" @click="search">搜索</div>
      <div class="btn btn-roseo" v-show="meta.selectedCount > 0" @click="deleteSelected">删除</div>
      <p class="notice">显示格式：<b>编码</b> - 词条 - 权重 - 序号 - id</p>
    </div>

    <div :style="{ height: `${heightContent}px` }" class="container tool-container">
      <div class="tool-panel" :style="{ height: `${heightContent}px` }">
        <section>
          <div class="title">码表格式</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn-item" v-for="item in dictFormatArray" :key="item.value">
                <div :class="['btn btn-primary', { 'btn-blue': dictFormatRead === item.value }]" @click="dictFormatRead = item.value">
                  {{ item.name }}
                </div>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="title">码表分隔符</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn-item" v-for="item in separatorArray" :key="item.value">
                <div :class="['btn btn-primary', { 'btn-blue': separatorRead === item.value }]" @click="separatorRead = item.value">
                  {{ item.name }}
                </div>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="title">码表读取</div>
          <div class="content">
            <div class="load-list">
              <div class="btn btn-ellipsis btn-orange btn-load" v-if="meta.fileName" @click="loadDictFile">{{ meta.fileName }}</div>
              <div class="btn btn-ellipsis btn-primary btn-load" v-else @click="loadDictFile">选择码表文件</div>
              <div class="btn btn-primary center btn-reload" @click="reloadCurrentFile">重新载入</div>
            </div>
          </div>
        </section>

        <section>
          <div class="title">双词库极速比对（Rust）</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn-item">
                <div class="btn btn-green" :class="{ disabled: !meta.loaded || diffLoading }" @click="compareWithSecondFile">
                  {{ diffLoading ? '比对中...' : '选择对比词库并比对' }}
                </div>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="title">字数筛选</div>
          <div class="content btn-list">
            <div class="btn-item" v-for="item in filterCharacterLengthArray" :key="item.value">
              <div
                @click="changeFilterWordLength(item.value)"
                :class="['btn btn-primary', { 'btn-blue': filterCharacterLength === item.value }]"
              >{{ item.name }}</div>
            </div>
          </div>
        </section>

        <section>
          <div class="title">选择 & 排序</div>
          <div class="content btn-list">
            <div class="btn-item"><div @click="selectAll" class="btn btn-green">全选</div></div>
            <div class="btn-item"><div @click="resetInputs" class="btn btn-orange">清选</div></div>
            <div class="btn-item"><div @click="sortDict" class="btn btn-primary">排序</div></div>
            <div class="btn-item"><div @click="shuffleAll" class="btn btn-primary">全部乱序</div></div>
          </div>
        </section>

        <section>
          <div class="title">查重 - 全部</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn-item"><div class="btn btn-primary" @click="checkRepetition(true, true)">单字</div></div>
              <div class="btn-item"><div class="btn btn-primary" @click="checkRepetition(false, true)">词组</div></div>
            </div>
          </div>
        </section>

        <section>
          <div class="title">查重 - 多余部分</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn-item"><div class="btn btn-primary" @click="checkRepetition(true, false)">单字</div></div>
              <div class="btn-item"><div class="btn btn-primary" @click="checkRepetition(false, false)">词组</div></div>
            </div>
          </div>
        </section>

        <section>
          <div class="title">操作</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn-item"><div class="btn btn-primary" @click="removePriority0">去除权重为 0 的词条</div></div>
              <div class="btn-item"><div class="btn btn-primary" @click="removeWordsAlreadyInMainDict">去除主表已存在的词条</div></div>
            </div>
          </div>
        </section>

        <hr />

        <section>
          <div class="title">码表保存</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn-item" v-for="item in separatorArray" :key="'s-' + item.value">
                <div :class="['btn btn-primary', { 'btn-green': separatorSave === item.value }]" @click="separatorSave = item.value">
                  {{ item.name }}
                </div>
              </div>
            </div>
            <div class="btn-list">
              <div class="btn-item" v-for="item in dictFormatArray" :key="'f-' + item.value">
                <div :class="['btn btn-primary', { 'btn-green': dictFormatSave === item.value }]" @click="dictFormatSave = item.value">
                  {{ item.name }}
                </div>
              </div>
            </div>
            <div class="load-list mb-2">
              <div v-if="saveFileNamePreview" class="btn btn-orange btn-load btn-ellipsis center">{{ saveFileNamePreview }}</div>
            </div>
            <div class="btn-list">
              <div class="btn-item">
                <div :class="['btn', 'center', 'btn-reload', labelOfSaveBtn === '保存成功' ? 'btn-green' : 'btn-primary']" @click="saveToFile(false)">
                  {{ labelOfSaveBtn }}
                </div>
              </div>
              <div class="btn-item">
                <div :class="['btn', 'center', labelOfSaveBtn === '保存成功' ? 'btn-green' : 'btn-primary']" @click="saveToFile(true)">
                  保存到源文件
                </div>
              </div>
            </div>
          </div>
        </section>

        <hr />

        <section>
          <div class="title">编码生成</div>
          <div class="content">
            <div class="btn-list">
              <div class="btn btn-primary center" @click="generateCodeForAllWords">生成所有词条的编码</div>
            </div>
          </div>
        </section>

        <hr />
        <section>
          <div class="title">使用说明</div>
          <div class="content">
            <div class="readme">
              <div class="readme-item">
                <h3>载入码表</h3>
                <p>请保证码表文件是 <i>UTF-8</i> 编码。选择词条与编码的排列方式和分隔符后点击 <i>重新载入</i> 即可。</p>
                <p>所有解析、比对、排序、去重均在 Rust 后台线程执行，支持百万级词条流畅滚动与比对。</p>
              </div>
              <div class="readme-item">
                <h3>保存码表</h3>
                <p>可选择保存为 <i>一词一码</i>、<i>一码一词</i>、<i>一码多词</i>、<i>纯词</i> 或 <i>Rime 自造词</i>，支持空格或 Tab 分隔。</p>
              </div>
              <div class="readme-item">
                <h3>移动词条到现有词库</h3>
                <p>移动到 Rime 码表时，会从当前文件删除对应词条并实时保存到原码表文件，操作前建议备份。</p>
              </div>
              <div class="readme-item">
                <h3>关于批量选择</h3>
                <p>点击整条即可选中；按住 <i>Shift</i> 键可批量连选。</p>
              </div>
            </div>
          </div>
        </section>
      </div>

      <!-- 主词条列表 -->
      <div class="list-container">
        <div class="group">
          <VirtualList
            ref="listRef"
            v-if="meta.viewRowCount > 0"
            :total-count="meta.viewRowCount"
            :item-size="listItemHeight"
            :height="heightContent"
            :revision="meta.revision"
            :fetch-slice="fetchSlice"
          >
            <template #default="{ item, rowIndex }">
              <div class="word-item" @mousedown="onWordMouseDown" @click="onSelectRow(item, rowIndex, $event)">
                <div class="checkbox-cell">
                  <div :class="['checkbox-item', { active: item.selected }]"></div>
                </div>
                <div class="code">{{ item.code }}</div>
                <div class="word">{{ item.word }}</div>
                <div v-if="item.priority" title="权重" class="priority">{{ item.priority }}</div>
                <div class="id">{{ rowIndex + 1 }}</div>
                <div class="id">{{ item.id }}</div>
                <div v-if="showWordOperations" class="operation">
                  <div v-if="wordOps.moveUpDown" class="up" @click.stop="moveWord(item.id, 'up')" title="上移"><img :src="iconUp" alt="move up" /></div>
                  <div v-if="wordOps.moveUpDown" class="down" @click.stop="moveWord(item.id, 'down')" title="下移"><img :src="iconDown" alt="move down" /></div>
                  <div v-if="wordOps.edit" class="down" @click.stop="wordEditing = { ...item }" title="编辑"><img :src="iconEdit" alt="edit" /></div>
                  <div v-if="wordOps.delete" class="down" @click.stop="deleteSingleWord(item.id)" title="删除"><img :src="iconDelete" alt="delete" /></div>
                </div>
              </div>
            </template>
          </VirtualList>
        </div>
      </div>
    </div>

    <!-- FOOTER -->
    <div class="footer">
      <div class="footer-left">
        <div class="link-list">
          <div class="link" @click="reloadCurrentFile">重载码表</div>
          <div class="link origin" @click="openCurrentYaml">{{ meta.fileName }}</div>
        </div>
        <div class="info-list">
          <div class="count">总<span class="number">{{ meta.totalCount }}</span></div>
          <div class="count" v-if="meta.totalCount !== meta.viewWordCount">显<span class="number">{{ meta.viewWordCount }}</span></div>
          <div class="count">选<span class="number">{{ meta.selectedCount }}</span></div>
        </div>
      </div>
      <div class="tip" :title="tipDisplayText"><span>{{ tipDisplayText }}</span></div>
    </div>
</template>

<script setup>
import { ref, computed, watch, onMounted, onBeforeUnmount } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'
import VirtualList from '../../components/VirtualList.vue'
import EditWordModal from '../../components/EditWordModal.vue'
import DiffModal from '../../components/DiffModal.vue'
import { applyAppearance, getListItemMetrics, systemPrefersDark } from '../../utils/appearance'
import { useTips } from '../../utils/useTips'
import { emptySessionMeta, parseErrorMessage, shakeDomFocus } from '../../utils/helpers'
import { DEFAULT_CONFIG, DEFAULT_WORD_OPERATIONS } from '../../utils/constants'

const { tipDisplayText, showTip, setProgressTip, clearProgressTip, clearTips } = useTips()

const separatorArray = [
  { name: '空格', value: ' ' },
  { name: 'Tab', value: '\t' },
]
const dictFormatArray = [
  { name: '一码多词', value: 'cww' },
  { name: '一码一词', value: 'cw' },
  { name: '一词一码', value: 'wc' },
  { name: '纯词', value: 'w' },
  { name: 'Rime自造词码表', value: 'rime_auto' },
]
const filterCharacterLengthArray = [
  { name: '无', value: 0 },
  { name: '一', value: 1 },
  { name: '二', value: 2 },
  { name: '三', value: 3 },
  { name: '四', value: 4 },
  { name: '五+', value: 5 },
]

const config = ref({ ...DEFAULT_CONFIG })
const listItemHeight = computed(() => getListItemMetrics(config.value.fontSize).itemHeight)
const wordOps = computed(() => ({ ...DEFAULT_WORD_OPERATIONS, ...(config.value.wordOperations || {}) }))
const showWordOperations = computed(() => wordOps.value.moveUpDown || wordOps.value.edit || wordOps.value.delete)
const isSysDark = ref(systemPrefersDark())
const meta = ref(emptySessionMeta())
const heightContent = ref(window.innerHeight - 74)
const listRef = ref(null)
const domInputWord = ref(null)
const domInputCode = ref(null)

const word = ref('')
const code = ref('')
const labelOfSaveBtn = ref('保存')
const separatorRead = ref('\t')
const separatorSave = ref('\t')
const dictFormatRead = ref('wc')
const dictFormatSave = ref('wc')
const filterCharacterLength = ref(0)

const dropdownFileList = ref([])
const showDropdown = ref(false)
const dropdownActiveFileIndex = ref(-1)
const dropdownActiveGroupIndex = ref(-1)
const targetDict = ref(null)
const wordEditing = ref(null)

const diffVisible = ref(false)
const diffLoading = ref(false)
const diffSummary = ref(null)
const compareFileName = ref('')

let lastChosenRowIndex = null
let unlistenConfig = null
let mediaQuery = null
let onMediaChange = null

const isDarkTheme = computed(() => {
  if (config.value.theme === 'black') return true
  if (config.value.theme === 'white') return false
  return isSysDark.value
})
const iconUp = computed(() => (isDarkTheme.value ? '/assets/img/up_white.svg' : '/assets/img/up.svg'))
const iconDown = computed(() => (isDarkTheme.value ? '/assets/img/down_white.svg' : '/assets/img/down.svg'))
const iconEdit = computed(() => (isDarkTheme.value ? '/assets/img/edit_white.svg' : '/assets/img/edit.svg'))
const iconDelete = computed(() => (isDarkTheme.value ? '/assets/img/delete_white.svg' : '/assets/img/delete.svg'))

const moveTargetFileList = computed(() => {
  const mainName = config.value.mainDictFileName || 'wubi86_jidian.dict.yaml'
  return dropdownFileList.value.filter(f => f.path !== mainName && f.path !== meta.value.fileName)
})

const canConfirmMove = computed(() => {
  if (!targetDict.value) return false
  if (targetDict.value.isGroupMode) return dropdownActiveGroupIndex.value !== -1
  return dropdownActiveFileIndex.value !== -1
})

function buildSavePath(withDir) {
  if (!meta.value.filePath) return ''
  const p = meta.value.filePath
  const sepIdx = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'))
  const dir = sepIdx >= 0 ? p.slice(0, sepIdx + 1) : ''
  const base = sepIdx >= 0 ? p.slice(sepIdx + 1) : p
  const dotIdx = base.lastIndexOf('.')
  const stem = dotIdx > 0 ? base.slice(0, dotIdx) : base
  const ext = dotIdx > 0 ? base.slice(dotIdx) : '.txt'
  const typeMap = { cww: '一码多词', wc: '一词一码', cw: '一码一词', w: '纯词', rime_auto: 'Rime格式' }
  const sepLabel = separatorSave.value === ' ' ? '空格分隔' : 'Tab分隔'
  const name = `${stem}_${typeMap[dictFormatSave.value] || ''}_${sepLabel}${ext}`
  return withDir ? `${dir}${name}` : name
}

const saveFileNamePreview = computed(() => buildSavePath(false))

function fetchSlice(offset, limit) {
  return invoke('get_view_slice', { session: 'tool', offset, limit })
}

async function loadDictFile() {
  const selected = await openDialog({
    multiple: false,
    filters: [{ name: 'Text / YAML', extensions: ['text', 'txt', 'yaml', 'yml'] }],
  })
  if (!selected) return
  await loadByPath(selected)
}

async function loadByPath(filePath) {
  setProgressTip('正在载入码表...')
  try {
    meta.value = await invoke('load_tool_dict_file', {
      filePath,
      separator: separatorRead.value,
      format: dictFormatRead.value,
    })
    word.value = ''
    filterCharacterLength.value = 0
    lastChosenRowIndex = null
    listRef.value?.resetScroll()
    showTip(`载入完成，共 ${meta.value.totalCount} 条`)
  } catch (err) {
    showTip(parseErrorMessage(err, '载入失败'), 4000)
  } finally {
    clearProgressTip()
  }
}

function reloadCurrentFile() {
  if (!meta.value.filePath) return
  loadByPath(meta.value.filePath)
}

async function compareWithSecondFile() {
  if (!meta.value.loaded || diffLoading.value) return
  const selected = await openDialog({
    multiple: false,
    title: '选择用于比对的第二个码表文件',
    filters: [{ name: 'Text / YAML', extensions: ['text', 'txt', 'yaml', 'yml'] }],
  })
  if (!selected) return
  diffLoading.value = true
  setProgressTip('正在比对两个词库...')
  try {
    const isYaml = selected.endsWith('.dict.yaml')
    compareFileName.value = selected.split(/[/\\]/).pop() || selected
    diffSummary.value = await invoke('tool_compare_with_file', {
      otherPath: selected,
      separator: separatorRead.value,
      format: isYaml ? 'yaml' : dictFormatRead.value,
    })
    diffVisible.value = true
  } catch (err) {
    showTip(parseErrorMessage(err, '比对失败'), 4000)
  } finally {
    diffLoading.value = false
    clearProgressTip()
  }
}

async function exportDiffTab(tab) {
  const labelMap = { onlyLocal: '仅当前表', onlyRemote: '仅对比表', changed: '内容不同' }
  const outPath = await saveDialog({
    defaultPath: `diff_${labelMap[tab] || tab}.txt`,
    filters: [{ name: 'Text', extensions: ['txt'] }],
  })
  if (!outPath) return
  try {
    const count = await invoke('export_diff_tab', { source: 'tool', tab, outPath })
    showTip(`已导出 ${count} 条到 ${outPath}`, 3000)
  } catch (err) {
    showTip(parseErrorMessage(err, '导出失败'), 4000)
  }
}

async function changeFilterWordLength(length) {
  filterCharacterLength.value = length
  meta.value = await invoke('filter_by_length', { session: 'tool', length })
  listRef.value?.resetScroll()
}

async function checkRepetition(filterSingle, withAll) {
  meta.value = await invoke('check_repetition', { session: 'tool', filterSingle, withAll })
  listRef.value?.resetScroll()
}

async function removePriority0() {
  const res = await invoke('remove_priority_zero', { session: 'tool' })
  meta.value = res.meta
  showTip(`已移除 ${res.removed} 条权重为 0 的词条`)
}

async function removeWordsAlreadyInMainDict() {
  setProgressTip('正在比对主码表并移除重复词条...')
  try {
    const res = await invoke('remove_words_in_main_dict', { session: 'tool' })
    meta.value = res.meta
    showTip(`已移除 ${res.removed} 条主表已存在词条`)
  } catch (err) {
    showTip(parseErrorMessage(err), 4000)
  } finally {
    clearProgressTip()
  }
}

function onWordMouseDown(e) {
  if (e.shiftKey) e.preventDefault()
}

async function onSelectRow(item, rowIndex, event) {
  if (event.shiftKey && lastChosenRowIndex !== null) {
    meta.value = await invoke('select_range', { session: 'tool', fromRow: lastChosenRowIndex, toRow: rowIndex })
    lastChosenRowIndex = null
  } else {
    const wasSelected = item.selected
    meta.value = await invoke('select_toggle', { session: 'tool', wordId: item.id })
    lastChosenRowIndex = wasSelected ? null : rowIndex
  }
}

async function selectAll() {
  meta.value = await invoke('select_all', { session: 'tool' })
}

async function resetInputs() {
  word.value = ''
  code.value = ''
  filterCharacterLength.value = 0
  lastChosenRowIndex = null
  meta.value = await invoke('refresh_view', { session: 'tool' })
  clearTips()
}

async function sortDict() {
  meta.value = await invoke('sort_dict', { session: 'tool' })
  showTip('排序完成')
}

async function shuffleAll() {
  meta.value = await invoke('shuffle_dict', { session: 'tool' })
  showTip('乱序完成')
}

async function addNewWord() {
  if (!word.value) {
    shakeDomFocus(domInputWord.value)
    return
  }
  if (!code.value) {
    shakeDomFocus(domInputCode.value)
    return
  }
  try {
    meta.value = await invoke('add_word', {
      session: 'tool',
      word: word.value,
      code: code.value,
      priority: '',
      note: '',
    })
  } catch (err) {
    showTip(parseErrorMessage(err))
  }
}

async function search() {
  meta.value = await invoke('search_words', { session: 'tool', code: code.value, word: word.value })
  listRef.value?.resetScroll()
}

function enterKeyPressed() {
  if (config.value.enterKeyBehavior === 'search') search()
  else if (config.value.enterKeyBehavior === 'add') addNewWord()
}

async function deleteSingleWord(wordId) {
  meta.value = await invoke('delete_word', { session: 'tool', wordId })
}

async function deleteSelected() {
  meta.value = await invoke('delete_selected', { session: 'tool' })
  lastChosenRowIndex = null
}

async function moveWord(wordId, direction) {
  const res = await invoke('move_word', { session: 'tool', wordId, direction, switchPriority: false })
  meta.value = res.meta
  if (res.message) showTip(res.message)
}

async function confirmEditWord(draft) {
  meta.value = await invoke('update_word', {
    session: 'tool',
    id: draft.id,
    word: draft.word,
    code: draft.code,
    priority: draft.priority || '',
    note: draft.note || '',
  })
  wordEditing.value = null
}

async function generateCodeForAllWords() {
  if (!meta.value.loaded) return
  setProgressTip('正在批量生成编码...')
  try {
    meta.value = await invoke('generate_codes_for_all', { session: 'tool' })
    showTip('编码生成完成')
  } catch (err) {
    showTip(parseErrorMessage(err), 4000)
  } finally {
    clearProgressTip()
  }
}

async function saveToFile(toOriginal) {
  if (!meta.value.loaded) return
  try {
    await invoke('save_tool_dict', {
      toOriginal,
      separator: separatorSave.value,
      format: dictFormatSave.value,
      outPath: toOriginal ? null : buildSavePath(true),
    })
    labelOfSaveBtn.value = '保存成功'
    showTip('保存成功')
    setTimeout(() => {
      labelOfSaveBtn.value = '保存'
    }, 2000)
  } catch (err) {
    showTip(parseErrorMessage(err, '保存失败'), 4000)
  }
}

async function setDropdownActiveIndex(fileIndex) {
  dropdownActiveFileIndex.value = fileIndex
  dropdownActiveGroupIndex.value = -1
  try {
    targetDict.value = await invoke('load_target_dict', {
      fileName: moveTargetFileList.value[fileIndex].path,
    })
  } catch (err) {
    showTip(parseErrorMessage(err))
  }
}

async function moveWordsToTargetDict() {
  try {
    meta.value = await invoke('move_selected_to_target', {
      session: 'tool',
      groupIndex: dropdownActiveGroupIndex.value,
    })
    showTip('移动成功')
    showDropdown.value = false
    dropdownActiveFileIndex.value = -1
    dropdownActiveGroupIndex.value = -1
    targetDict.value = null
  } catch (err) {
    showTip(parseErrorMessage(err))
  }
}

function openCurrentYaml() {
  if (!meta.value.filePath) return
  invoke('open_dict_outside', { fileName: meta.value.filePath }).catch(() => {})
}

watch(code, (val) => {
  const clean = val.replace(/[^A-Za-z ]/g, '')
  if (clean !== val) code.value = clean
})

watch(word, async (val, oldVal) => {
  if (val.length < (oldVal || '').length) return
  if (/[a-z]/i.test(val)) return
  code.value = await invoke('decode_word_cmd', { word: val })
})

watch(
  () => meta.value.selectedCount,
  (n) => {
    if (n === 0) showDropdown.value = false
  }
)

function onResize() {
  heightContent.value = window.innerHeight - 74
}

function onKeydown(event) {
  if (event.key === 's' && (event.ctrlKey || event.metaKey)) {
    event.preventDefault()
    saveToFile(false)
  } else if (event.key === 'ArrowDown' && meta.value.singleSelectedId !== null) {
    event.preventDefault()
    moveWord(meta.value.singleSelectedId, 'down')
  } else if (event.key === 'ArrowUp' && meta.value.singleSelectedId !== null) {
    event.preventDefault()
    moveWord(meta.value.singleSelectedId, 'up')
  }
}

onMounted(async () => {
  window.addEventListener('resize', onResize)
  window.addEventListener('keydown', onKeydown)
  if (window.matchMedia) {
    mediaQuery = window.matchMedia('(prefers-color-scheme: dark)')
    onMediaChange = (e) => { isSysDark.value = e.matches }
    isSysDark.value = mediaQuery.matches
    mediaQuery.addEventListener('change', onMediaChange)
  }
  config.value = await invoke('get_config')
  applyAppearance(config.value)
  dropdownFileList.value = await invoke('get_file_list')
  meta.value = await invoke('get_session_meta', { session: 'tool' })

  unlistenConfig = await listen('config-updated', (e) => {
    config.value = e.payload
    applyAppearance(config.value)
  })
})

onBeforeUnmount(() => {
  window.removeEventListener('resize', onResize)
  window.removeEventListener('keydown', onKeydown)
  if (mediaQuery && onMediaChange) mediaQuery.removeEventListener('change', onMediaChange)
  unlistenConfig?.()
})
</script>
