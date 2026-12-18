<template>
  <div
    ref="scrollerRef"
    class="virtual-list vlist-scroller"
    :style="{ height: `${height}px` }"
    @scroll="onScroll"
  >
    <div class="vlist-spacer" :style="{ height: `${spacerHeight}px` }">
      <div
        v-for="entry in visibleEntries"
        :key="entry.item ? entry.item.uid : `ph-${entry.rowIndex}`"
        class="vlist-row"
        :style="{
          height: `${entry.height}px`,
          transform: `translateY(${entry.top}px)`,
        }"
      >
        <slot v-if="entry.item" :item="entry.item" :row-index="entry.rowIndex" />
      </div>
    </div>
  </div>
</template>

<script setup>
import { ref, computed, watch, onMounted } from 'vue'

// 防止 80 万行 × 24px = 1920 万 px 超过 macOS WKWebView 元素最大高度限制
const MAX_SCROLL_HEIGHT = 10_000_000
const BUFFER_ROWS = 40
const PAGE_SIZE = 200
const MAX_CACHED_PAGES = 16

const props = defineProps({
  totalCount: { type: Number, required: true },
  itemSize: { type: Number, default: 24 },
  headerSize: { type: Number, default: 0 },
  headerIndices: { type: Array, default: () => [] },
  height: { type: Number, default: 600 },
  revision: { type: Number, default: 0 },
  fetchSlice: { type: Function, required: true },
})

const scrollerRef = ref(null)
const scrollTop = ref(0)
const cacheVersion = ref(0)
const pageCache = new Map()
const inflight = new Set()

const effectiveHeaderSize = computed(() => props.headerSize || props.itemSize)
const headerDelta = computed(() => effectiveHeaderSize.value - props.itemSize)

function lowerBound(arr, target) {
  let lo = 0
  let hi = arr.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (arr[mid] < target) lo = mid + 1
    else hi = mid
  }
  return lo
}

const realTotalHeight = computed(() => {
  const headers = props.headerIndices
  return props.totalCount * props.itemSize + (headers ? headers.length : 0) * headerDelta.value
})
const spacerHeight = computed(() => Math.min(realTotalHeight.value, MAX_SCROLL_HEIGHT))

const maxScrollTop = computed(() => Math.max(0, spacerHeight.value - props.height))
const maxRealScrollTop = computed(() => Math.max(0, realTotalHeight.value - props.height))

const virtualOffset = computed(() => {
  if (maxScrollTop.value === 0) return 0
  if (realTotalHeight.value <= MAX_SCROLL_HEIGHT) return scrollTop.value
  return (scrollTop.value / maxScrollTop.value) * maxRealScrollTop.value
})

function rowAtOffset(y) {
  if (y <= 0 || props.totalCount === 0) return 0
  if (y >= realTotalHeight.value) return props.totalCount
  const itemSize = props.itemSize
  const delta = headerDelta.value
  const headers = props.headerIndices
  if (delta === 0 || !headers || headers.length === 0) {
    return Math.min(props.totalCount, Math.floor(y / itemSize))
  }
  let lo = 0
  let hi = headers.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    const bottom = (headers[mid] + 1) * itemSize + (mid + 1) * delta
    if (bottom <= y) lo = mid + 1
    else hi = mid
  }
  if (lo < headers.length && headers[lo] * itemSize + lo * delta <= y) {
    return headers[lo]
  }
  return Math.min(props.totalCount, Math.max(0, Math.floor((y - lo * delta) / itemSize)))
}

const startRow = computed(() => {
  if (props.totalCount === 0) return 0
  return Math.max(0, rowAtOffset(virtualOffset.value) - BUFFER_ROWS)
})

const endRow = computed(() => {
  if (props.totalCount === 0) return 0
  return Math.min(props.totalCount, rowAtOffset(virtualOffset.value + props.height) + 1 + BUFFER_ROWS)
})

function getCachedItem(rowIndex) {
  const pageIdx = Math.floor(rowIndex / PAGE_SIZE)
  const page = pageCache.get(pageIdx)
  if (!page) return null
  return page[rowIndex - pageIdx * PAGE_SIZE] || null
}

async function ensurePages(rev, from, to) {
  if (to <= from) return
  const firstPage = Math.floor(from / PAGE_SIZE)
  const lastPage = Math.floor((to - 1) / PAGE_SIZE)
  const tasks = []

  for (let p = firstPage; p <= lastPage; p++) {
    if (pageCache.has(p) || inflight.has(p)) continue
    inflight.add(p)
    const offset = p * PAGE_SIZE
    tasks.push(
      props.fetchSlice(offset, PAGE_SIZE)
        .then(rows => {
          if (rev !== props.revision) return
          if (pageCache.size >= MAX_CACHED_PAGES) {
            const oldestKey = pageCache.keys().next().value
            pageCache.delete(oldestKey)
          }
          pageCache.set(p, rows || [])
          cacheVersion.value++
        })
        .catch(() => {})
        .finally(() => {
          inflight.delete(p)
        })
    )
  }
  if (tasks.length) {
    await Promise.all(tasks)
  }
}

const visibleEntries = computed(() => {
  void cacheVersion.value
  const list = []
  const offset = virtualOffset.value
  const st = scrollTop.value
  const itemSize = props.itemSize
  const hSize = effectiveHeaderSize.value
  const delta = headerDelta.value
  const headers = props.headerIndices
  const useHeaders = delta !== 0 && headers && headers.length > 0
  let hIdx = useHeaders ? lowerBound(headers, startRow.value) : 0
  for (let i = startRow.value; i < endRow.value; i++) {
    const isHeader = useHeaders && hIdx < headers.length && headers[hIdx] === i
    const rowTop = i * itemSize + hIdx * delta
    const rowHeight = isHeader ? hSize : itemSize
    if (isHeader) hIdx++
    list.push({
      rowIndex: i,
      top: st + (rowTop - offset),
      height: rowHeight,
      item: getCachedItem(i),
    })
  }
  return list
})

function onScroll(e) {
  scrollTop.value = e.target.scrollTop
}

function resetScroll() {
  if (scrollerRef.value) {
    scrollerRef.value.scrollTop = 0
  }
  scrollTop.value = 0
}

watch(
  () => [props.revision, props.totalCount],
  () => {
    pageCache.clear()
    inflight.clear()
    cacheVersion.value++
    if (scrollerRef.value && scrollTop.value > maxScrollTop.value) {
      scrollerRef.value.scrollTop = 0
      scrollTop.value = 0
    }
    ensurePages(props.revision, startRow.value, endRow.value)
  }
)

watch(maxScrollTop, max => {
  if (scrollTop.value > max) {
    scrollTop.value = max
    if (scrollerRef.value) {
      scrollerRef.value.scrollTop = max
    }
  }
})

watch(
  () => [startRow.value, endRow.value],
  ([s, e]) => {
    ensurePages(props.revision, s, e)
  }
)

onMounted(() => {
  ensurePages(props.revision, startRow.value, endRow.value)
})

defineExpose({ resetScroll })
</script>

<style scoped>
.vlist-scroller {
  overflow-y: auto;
  overflow-x: hidden;
  position: relative;
  will-change: scroll-position;
}
.vlist-spacer {
  position: relative;
  width: 100%;
}
.vlist-row {
  position: absolute;
  left: 0;
  right: 0;
  top: 0;
  box-sizing: border-box;
}
</style>
