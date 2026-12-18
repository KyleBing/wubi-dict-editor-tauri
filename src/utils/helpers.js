export function shakeDom(dom) {
  if (!dom) return
  dom.classList.add('animated', 'shake')
  setTimeout(() => {
    dom.classList.remove('animated', 'shake')
  }, 250)
}

export function shakeDomFocus(dom) {
  if (!dom) return
  shakeDom(dom)
  dom.focus?.()
}

export function dateFormatter(date, formatString = 'yyyy-MM-dd hh:mm:ss') {
  const d = date instanceof Date ? date : new Date(date)
  if (Number.isNaN(d.getTime())) return ''
  const map = {
    'M+': d.getMonth() + 1,
    'd+': d.getDate(),
    'h+': d.getHours(),
    'm+': d.getMinutes(),
    's+': d.getSeconds(),
    'q+': Math.floor((d.getMonth() + 3) / 3),
    S: d.getMilliseconds(),
  }
  let res = formatString
  if (/(y+)/.test(res)) {
    res = res.replace(RegExp.$1, String(d.getFullYear()).slice(4 - RegExp.$1.length))
  }
  for (const k in map) {
    if (new RegExp(`(${k})`).test(res)) {
      const val = String(map[k])
      res = res.replace(RegExp.$1, RegExp.$1.length === 1 ? val : (`00${val}`).slice(val.length))
    }
  }
  return res
}

export function parseErrorMessage(err, fallback = '操作失败') {
  if (!err) return fallback
  if (typeof err === 'string') {
    if (err === '__CONFLICT__') return '云端已有更新，请重新对比后再上传'
    try {
      const parsed = JSON.parse(err)
      if (parsed && parsed.message) return parsed.message
    } catch {
      // plain string
    }
    return err
  }
  return err.message || fallback
}

export function emptySessionMeta() {
  return {
    loaded: false,
    fileName: '',
    filePath: '',
    isGroupMode: false,
    totalCount: 0,
    viewWordCount: 0,
    viewRowCount: 0,
    selectedCount: 0,
    singleSelectedId: null,
    activeGroupIndex: -1,
    groups: [],
    headerRowIndices: [],
    revision: 0,
  }
}
