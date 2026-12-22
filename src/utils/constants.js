export const DEFAULT_BASE_URL = 'https://kylebing.cn/wubi/portal/'
export const USER_DICT_FILE_NAME = 'wubi86_jidian_user.dict.yaml'
export const EXTRA_DICT_FILE_NAME = 'wubi86_jidian_extra.dict.yaml'

/** 是否管理员（登录返回 role=admin 或 group_id=1） */
export function isAdminUser(userInfo) {
  if (!userInfo) return false
  if (userInfo.role === 'admin') return true
  const gid = userInfo.group_id ?? userInfo.groupId
  return Number(gid) === 1
}
export const AUTO_SYNC_INTERVAL_MS = 10 * 60 * 1000
export const AUTO_SYNC_AFTER_SAVE_MS = 3000
export const PAID_NOTE = '注册需要付费。'

const LEGACY_ONLINE_BASE_URLS = [
  'https://kylebing.cn/portal/wubi/',
  'https://kylebing.cn/portal-wubi/',
  'https://kylebing.cn/wubi-manager/',
  'https://kylebing.cn/portal/',
  'https://kylebing.cn/wubi/',
]

export function migrateBaseURL(baseURL) {
  let base = String(baseURL || '').trim()
  if (!base) return DEFAULT_BASE_URL
  if (base.startsWith('http://kylebing.cn/')) {
    base = 'https://' + base.slice('http://'.length)
  }
  const withSlash = base.endsWith('/') ? base : base + '/'
  if (withSlash === DEFAULT_BASE_URL) return DEFAULT_BASE_URL
  if (LEGACY_ONLINE_BASE_URLS.some(p => withSlash === p || withSlash.startsWith(p))) {
    return DEFAULT_BASE_URL
  }
  return base
}

export function resolveBaseURL(baseURL) {
  let base = migrateBaseURL(baseURL || DEFAULT_BASE_URL)
  if (!base.endsWith('/')) base += '/'
  return base
}

function managerPublicBase(baseURL) {
  const base = resolveBaseURL(baseURL).replace(/\/$/, '')
  if (base.includes('/portal')) return base.replace('/portal', '/manager')
  return `${base}/wubi/manager`
}

export function registerApplyHref(baseURL) {
  return `${managerPublicBase(baseURL)}/#/register-apply`
}

export function registerHref(baseURL) {
  return `${managerPublicBase(baseURL)}/#/register`
}

export const DEFAULT_WORD_OPERATIONS = {
  moveUpDown: true,
  swapPriority: true,
  edit: true,
  delete: true,
}

/** 右侧工具面板：当前 Tab + 同步「更多」展开（仅存 localStorage） */
export const TOOL_PANEL_TAB_STORAGE_KEY = 'wubi-dict-editor:toolPanelTab'
export const DEFAULT_TOOL_PANEL_TAB = 'check'
export const TOOL_PANEL_SYNC_MORE_KEY = 'wubi-dict-editor:toolPanelSyncMore'

export const DEFAULT_CONFIG = {
  initFileName: USER_DICT_FILE_NAME,
  baseURL: DEFAULT_BASE_URL,
  autoDeployOnAdd: false,
  autoDeployOnDelete: false,
  autoDeployOnEdit: false,
  autoDeployOnSave: true,
  autoSyncUserDict: false,
  enterKeyBehavior: 'add',
  rimeHomeDir: '',
  rimeExecDir: '',
  searchMethod: 'both',
  chosenGroupIndex: -1,
  theme: 'auto',
  fontSize: 13,
  wordOperations: { ...DEFAULT_WORD_OPERATIONS },
  hasSetDictMap: false,
  isToolPanelShowing: true,
  fileNameList: [],
  mainDictFileName: 'wubi86_jidian.dict.yaml',
  pinyinDictFileName: 'pinyin_simp.dict.yaml',
  compoundExcludeGroups: {},
  userInfo: null,
}
