<template>
  <div class="compare-view" :style="{ height: `${height}px` }">
    <!-- 顶部筛选与批量操作栏 -->
    <div class="compare-toolbar">
      <div class="compare-filters">
        <div
          :class="['compare-tab', { active: meta.filter === 'all' }]"
          @click="setFilter('all')"
        >全部差异 {{ meta.totalDiffCount }}</div>
        <div
          v-if="meta.changedCount > 0"
          :class="['compare-tab tab-changed', { active: meta.filter === 'changed' }]"
          @click="setFilter('changed')"
        >内容不同 {{ meta.changedCount }}</div>
        <div
          :class="['compare-tab tab-left', { active: meta.filter === 'onlyLeft' }]"
          @click="setFilter('onlyLeft')"
        >仅左边 {{ meta.onlyLeftCount }}</div>
        <div
          :class="['compare-tab tab-right', { active: meta.filter === 'onlyRight' }]"
          @click="setFilter('onlyRight')"
        >仅右边 {{ meta.onlyRightCount }}</div>
        <span class="compare-stat">按编码+词条 · 相同 {{ meta.sameCount }} · {{ meta.elapsedMs }} ms</span>
      </div>

      <div class="compare-actions">
        <div class="compare-search">
          <input
            v-model="localQuery"
            type="text"
            placeholder="筛选词条/编码/备注..."
            @input="onQueryInput"
          />
          <span v-if="localQuery" class="compare-search-clear" @click="clearQuery">×</span>
        </div>
        <button
          class="cmp-batch-btn"
          :disabled="busy || !canBatchToLeft"
          title="将当前筛选结果中的右侧词条全部合并/覆盖到左侧当前码表"
          @click="$emit('apply-batch', 'toLeft')"
        >← 全部采纳右侧</button>
        <button
          class="cmp-batch-btn"
          :disabled="busy || !canBatchToRight"
          title="将当前筛选结果中的左侧词条全部合并/覆盖到右侧对比码表"
          @click="$emit('apply-batch', 'toRight')"
        >全部同步右侧 →</button>
      </div>
    </div>

    <!-- 左右列标题 -->
    <div class="compare-cols-header">
      <div class="compare-col-title">
        <span class="compare-side-badge left">当前</span>
        <span class="compare-filename" :title="meta.leftPath">{{ meta.leftName }}</span>
        <span class="compare-count">({{ meta.leftCount }})</span>
        <span v-if="meta.leftDirty" class="compare-dirty">未保存</span>
        <button
          v-if="meta.leftDirty"
          class="cmp-save-btn"
          :disabled="busy"
          @click="$emit('save-left')"
        >保存</button>
      </div>
      <div class="compare-gutter-header">操作</div>
      <div class="compare-col-title">
        <span class="compare-side-badge right">对比</span>
        <span class="compare-filename" :title="meta.rightPath">{{ meta.rightName }}</span>
        <span class="compare-count">({{ meta.rightCount }})</span>
        <span v-if="meta.rightDirty" class="compare-dirty">未保存</span>
        <button
          v-if="meta.rightDirty"
          class="cmp-save-btn"
          :disabled="busy"
          @click="$emit('save-right')"
        >保存</button>
      </div>
    </div>

    <!-- 差异虚拟列表 -->
    <VirtualList
      v-if="meta.filteredCount > 0"
      ref="listRef"
      :total-count="meta.filteredCount"
      :item-size="rowHeight"
      :height="listHeight"
      :revision="meta.revision"
      :fetch-slice="fetchSlice"
      class="compare-list"
    >
      <template #default="{ item }">
        <div :class="['compare-row', `kind-${item.kind}`]">
          <!-- 左侧：当前码表 -->
          <div :class="['compare-cell', 'left', { empty: !item.left }]">
            <template v-if="item.left">
              <span class="c-code" :title="item.left.code">{{ item.left.code }}</span>
              <span class="c-word" :title="item.left.word">{{ item.left.word }}</span>
              <span
                v-if="item.left.groupName"
                :class="['c-group', { diff: isFieldDiff(item, 'groupName') }]"
                :title="item.left.groupName"
              >{{ item.left.groupName }}</span>
              <span
                :class="['c-priority', { diff: isFieldDiff(item, 'priority') }]"
                title="权重"
              >{{ item.left.priority || (isFieldDiff(item, 'priority') ? '∅' : '') }}</span>
              <span
                v-if="item.left.note || isFieldDiff(item, 'note')"
                :class="['c-note', { diff: isFieldDiff(item, 'note') }]"
                :title="item.left.note"
              >{{ item.left.note || '∅' }}</span>
              <button
                class="c-del"
                :disabled="busy"
                title="从当前码表删除"
                @click="$emit('apply', { kind: item.kind, key: item.key, action: 'deleteLeft' })"
              >×</button>
            </template>
          </div>

          <!-- 中间：左右同步按钮 -->
          <div class="compare-gutter">
            <button
              v-if="item.kind === 'onlyRight' || item.kind === 'changed'"
              class="c-arrow to-left"
              :disabled="busy"
              :title="item.kind === 'changed' ? '用右侧覆盖当前码表' : '添加到当前码表'"
              @click="$emit('apply', { kind: item.kind, key: item.key, action: 'toLeft' })"
            >←</button>
            <button
              v-if="item.kind === 'onlyLeft' || item.kind === 'changed'"
              class="c-arrow to-right"
              :disabled="busy"
              :title="item.kind === 'changed' ? '用当前码表覆盖对比码表' : '添加到对比码表'"
              @click="$emit('apply', { kind: item.kind, key: item.key, action: 'toRight' })"
            >→</button>
          </div>

          <!-- 右侧：对比码表 -->
          <div :class="['compare-cell', 'right', { empty: !item.right }]">
            <template v-if="item.right">
              <span class="c-code" :title="item.right.code">{{ item.right.code }}</span>
              <span class="c-word" :title="item.right.word">{{ item.right.word }}</span>
              <span
                v-if="item.right.groupName"
                :class="['c-group', { diff: isFieldDiff(item, 'groupName') }]"
                :title="item.right.groupName"
              >{{ item.right.groupName }}</span>
              <span
                :class="['c-priority', { diff: isFieldDiff(item, 'priority') }]"
                title="权重"
              >{{ item.right.priority || (isFieldDiff(item, 'priority') ? '∅' : '') }}</span>
              <span
                v-if="item.right.note || isFieldDiff(item, 'note')"
                :class="['c-note', { diff: isFieldDiff(item, 'note') }]"
                :title="item.right.note"
              >{{ item.right.note || '∅' }}</span>
              <button
                class="c-del"
                :disabled="busy"
                title="从对比码表删除"
                @click="$emit('apply', { kind: item.kind, key: item.key, action: 'deleteRight' })"
              >×</button>
            </template>
          </div>
        </div>
      </template>
    </VirtualList>

    <div v-else class="compare-empty" :style="{ height: `${listHeight}px` }">
      <template v-if="meta.totalDiffCount === 0">两份码表完全一致</template>
      <template v-else>当前筛选条件下没有差异</template>
    </div>
  </div>
</template>

<script setup>
import { ref, computed, watch, onBeforeUnmount } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import VirtualList from './VirtualList.vue'

const props = defineProps({
  meta: { type: Object, required: true },
  height: { type: Number, required: true },
  itemHeight: { type: Number, default: 24 },
  busy: { type: Boolean, default: false },
})

const emit = defineEmits(['set-filter', 'apply', 'apply-batch', 'save-left', 'save-right'])

const listRef = ref(null)
const localQuery = ref(props.meta.query || '')
let queryTimer = null

const rowHeight = computed(() => Math.max(24, props.itemHeight))
const listHeight = computed(() => Math.max(120, props.height - 72))

const canBatchToLeft = computed(() => {
  if (props.meta.filteredCount === 0) return false
  if (props.meta.filter === 'onlyLeft') return false
  return props.meta.onlyRightCount > 0 || props.meta.changedCount > 0
})

const canBatchToRight = computed(() => {
  if (props.meta.filteredCount === 0) return false
  if (props.meta.filter === 'onlyRight') return false
  return props.meta.onlyLeftCount > 0 || props.meta.changedCount > 0
})

watch(
  () => props.meta.query,
  val => {
    if ((val || '') !== localQuery.value) {
      localQuery.value = val || ''
    }
  }
)

watch(
  () => [props.meta.rightPath, props.meta.filter],
  () => {
    listRef.value?.resetScroll()
  }
)

function setFilter(nextFilter) {
  if (nextFilter === props.meta.filter) return
  emit('set-filter', { filter: nextFilter, query: localQuery.value })
}

function onQueryInput() {
  if (queryTimer) clearTimeout(queryTimer)
  queryTimer = setTimeout(() => {
    emit('set-filter', { filter: props.meta.filter, query: localQuery.value })
  }, 150)
}

function clearQuery() {
  localQuery.value = ''
  if (queryTimer) clearTimeout(queryTimer)
  emit('set-filter', { filter: props.meta.filter, query: '' })
}

function isFieldDiff(item, field) {
  if (item.kind !== 'changed' || !item.left || !item.right) return false
  return (item.left[field] || '') !== (item.right[field] || '')
}

async function fetchSlice(offset, limit) {
  return invoke('main_compare_get_slice', { offset, limit })
}

onBeforeUnmount(() => {
  if (queryTimer) clearTimeout(queryTimer)
})
</script>

<style scoped>
.compare-view {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
  background: #fff;
  color: #222;
}

.compare-toolbar {
  height: 40px;
  box-sizing: border-box;
  padding: 0 10px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-bottom: 1px solid #e6e6e6;
  background: #fafafa;
  flex-shrink: 0;
}

.compare-filters {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  overflow: hidden;
}

.compare-tab {
  font-size: 12px;
  line-height: 22px;
  padding: 0 8px;
  border-radius: 3px;
  cursor: pointer;
  white-space: nowrap;
  border: 1px solid #dcdcdc;
  background: #fff;
  color: #444;
  user-select: none;
}
.compare-tab:hover {
  border-color: #bbb;
}
.compare-tab.active {
  background: #4b5563;
  border-color: #4b5563;
  color: #fff;
}
.compare-tab.tab-changed.active {
  background: #d97706;
  border-color: #d97706;
}
.compare-tab.tab-left.active {
  background: #007aff;
  border-color: #007aff;
}
.compare-tab.tab-right.active {
  background: #16a34a;
  border-color: #16a34a;
}

.compare-stat {
  font-size: 12px;
  color: #888;
  margin-left: 6px;
  white-space: nowrap;
}

.compare-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.compare-search {
  position: relative;
  display: flex;
  align-items: center;
}
.compare-search input {
  width: 150px;
  height: 24px;
  box-sizing: border-box;
  font-size: 12px;
  padding: 0 20px 0 7px;
  border: 1px solid #d4d4d4;
  border-radius: 3px;
  background: #fff;
  color: inherit;
}
.compare-search-clear {
  position: absolute;
  right: 5px;
  cursor: pointer;
  font-size: 14px;
  line-height: 1;
  color: #999;
}
.compare-search-clear:hover {
  color: #333;
}

.cmp-batch-btn,
.cmp-save-btn {
  height: 24px;
  padding: 0 8px;
  font-size: 12px;
  border-radius: 3px;
  border: 1px solid #d0d0d0;
  background: #fff;
  color: #333;
  cursor: pointer;
  white-space: nowrap;
}
.cmp-batch-btn:hover:not(:disabled) {
  background: #f0f0f0;
  border-color: #b5b5b5;
}
.cmp-batch-btn:disabled,
.cmp-save-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.cmp-save-btn {
  height: 20px;
  padding: 0 7px;
  background: #16a34a;
  border-color: #16a34a;
  color: #fff;
}
.cmp-save-btn:hover:not(:disabled) {
  background: #15803d;
}

.compare-cols-header {
  height: 32px;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  border-bottom: 1px solid #e0e0e0;
  background: #f3f4f6;
  font-size: 12px;
  flex-shrink: 0;
}

.compare-col-title {
  flex: 1 1 0;
  min-width: 0;
  padding: 0 10px;
  display: flex;
  align-items: center;
  gap: 6px;
}

.compare-gutter-header {
  width: 68px;
  flex-shrink: 0;
  text-align: center;
  color: #888;
  border-left: 1px solid #e0e0e0;
  border-right: 1px solid #e0e0e0;
  line-height: 31px;
}

.compare-side-badge {
  font-size: 11px;
  padding: 1px 5px;
  border-radius: 2px;
  flex-shrink: 0;
  font-weight: 600;
}
.compare-side-badge.left {
  background: rgba(0, 122, 255, 0.12);
  color: #0066d6;
}
.compare-side-badge.right {
  background: rgba(22, 163, 74, 0.14);
  color: #15803d;
}

.compare-filename {
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.compare-count {
  color: #777;
  flex-shrink: 0;
}
.compare-dirty {
  font-size: 11px;
  color: #d97706;
  flex-shrink: 0;
}

.compare-row {
  height: 100%;
  box-sizing: border-box;
  display: flex;
  align-items: stretch;
  border-bottom: 1px solid #efefef;
  font-size: var(--fz-list, 14px);
}
.compare-row:hover {
  filter: brightness(0.975);
}

.compare-cell {
  flex: 1 1 0;
  min-width: 0;
  padding: var(--item-padding-y, 3px) 8px;
  display: flex;
  align-items: center;
  gap: 8px;
  position: relative;
}
.compare-cell.empty {
  background: repeating-linear-gradient(
    -45deg,
    rgba(128, 128, 128, 0.03),
    rgba(128, 128, 128, 0.03) 6px,
    rgba(128, 128, 128, 0.065) 6px,
    rgba(128, 128, 128, 0.065) 12px
  );
}

.kind-onlyLeft .compare-cell.left {
  background: rgba(0, 122, 255, 0.09);
}
.kind-onlyRight .compare-cell.right {
  background: rgba(46, 160, 67, 0.11);
}
.kind-changed .compare-cell.left {
  background: rgba(218, 54, 51, 0.075);
}
.kind-changed .compare-cell.right {
  background: rgba(46, 160, 67, 0.085);
}

.c-code {
  flex: 0 0 68px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: calc(var(--fz-list, 14px) - 1px);
  color: #444;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.c-word {
  flex: 1 1 0;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.c-group {
  font-size: 11px;
  padding: 0 4px;
  border-radius: 2px;
  background: rgba(128, 128, 128, 0.12);
  color: #666;
  max-width: 80px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex-shrink: 0;
}
.c-priority {
  flex: 0 0 auto;
  min-width: 28px;
  text-align: right;
  font-size: calc(var(--fz-list, 14px) - 2px);
  color: #777;
  padding: 0 3px;
  border-radius: 2px;
}
.c-note {
  flex: 0 1 90px;
  min-width: 0;
  font-size: calc(var(--fz-list, 14px) - 2px);
  color: #777;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 0 3px;
  border-radius: 2px;
}
.compare-cell.left .diff {
  background: rgba(218, 54, 51, 0.22);
  color: #991b1b;
  font-weight: 600;
}
.compare-cell.right .diff {
  background: rgba(46, 160, 67, 0.24);
  color: #166534;
  font-weight: 600;
}

.c-del {
  flex-shrink: 0;
  width: 18px;
  height: 18px;
  line-height: 16px;
  padding: 0;
  border: none;
  border-radius: 2px;
  background: transparent;
  color: #999;
  font-size: 14px;
  cursor: pointer;
  opacity: 0;
}
.compare-row:hover .c-del {
  opacity: 0.7;
}
.c-del:hover:not(:disabled) {
  opacity: 1 !important;
  background: rgba(218, 54, 51, 0.18);
  color: #dc2626;
}

.compare-gutter {
  width: 68px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  border-left: 1px solid #e6e6e6;
  border-right: 1px solid #e6e6e6;
  background: #fafafa;
}
.c-arrow {
  width: 24px;
  height: 18px;
  line-height: 16px;
  padding: 0;
  border: 1px solid #d4d4d4;
  border-radius: 2px;
  background: #fff;
  color: #444;
  font-size: 12px;
  cursor: pointer;
}
.c-arrow.to-left:hover:not(:disabled) {
  background: #007aff;
  border-color: #007aff;
  color: #fff;
}
.c-arrow.to-right:hover:not(:disabled) {
  background: #16a34a;
  border-color: #16a34a;
  color: #fff;
}
.c-arrow:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.compare-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  color: #888;
  font-size: 14px;
}

/* 暗色主题 */
:global(html.theme-dark) .compare-view {
  background: #1e1e1e;
  color: #ddd;
}
:global(html.theme-dark) .compare-toolbar,
:global(html.theme-dark) .compare-gutter {
  background: #252526;
  border-color: #363636;
}
:global(html.theme-dark) .compare-cols-header,
:global(html.theme-dark) .compare-gutter-header {
  background: #2b2b2c;
  border-color: #3a3a3a;
}
:global(html.theme-dark) .compare-tab,
:global(html.theme-dark) .cmp-batch-btn,
:global(html.theme-dark) .compare-search input,
:global(html.theme-dark) .c-arrow {
  background: #2d2d2d;
  border-color: #454545;
  color: #ddd;
}
:global(html.theme-dark) .compare-row {
  border-bottom-color: #2f2f2f;
}
:global(html.theme-dark) .c-code {
  color: #bbb;
}
:global(html.theme-dark) .c-priority,
:global(html.theme-dark) .c-note,
:global(html.theme-dark) .c-group {
  color: #aaa;
}
:global(html.theme-dark) .compare-cell.left .diff {
  color: #fca5a5;
}
:global(html.theme-dark) .compare-cell.right .diff {
  color: #86efac;
}

@media (prefers-color-scheme: dark) {
  :global(html.theme-auto) .compare-view {
    background: #1e1e1e;
    color: #ddd;
  }
  :global(html.theme-auto) .compare-toolbar,
  :global(html.theme-auto) .compare-gutter {
    background: #252526;
    border-color: #363636;
  }
  :global(html.theme-auto) .compare-cols-header,
  :global(html.theme-auto) .compare-gutter-header {
    background: #2b2b2c;
    border-color: #3a3a3a;
  }
  :global(html.theme-auto) .compare-tab,
  :global(html.theme-auto) .cmp-batch-btn,
  :global(html.theme-auto) .compare-search input,
  :global(html.theme-auto) .c-arrow {
    background: #2d2d2d;
    border-color: #454545;
    color: #ddd;
  }
  :global(html.theme-auto) .compare-row {
    border-bottom-color: #2f2f2f;
  }
  :global(html.theme-auto) .c-code {
    color: #bbb;
  }
  :global(html.theme-auto) .c-priority,
  :global(html.theme-auto) .c-note,
  :global(html.theme-auto) .c-group {
    color: #aaa;
  }
  :global(html.theme-auto) .compare-cell.left .diff {
    color: #fca5a5;
  }
  :global(html.theme-auto) .compare-cell.right .diff {
    color: #86efac;
  }
}
</style>
