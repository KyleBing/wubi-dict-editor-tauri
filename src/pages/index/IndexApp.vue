<template>
  <EditWordModal
      :word="wordEditing"
      :current-file-name="meta.fileName"
      :file-name-map="fileNameListMap"
      :show-meta="true"
      @close="wordEditing = null"
      @confirm="confirmEditWord"
    />

    <DiffModal
      :visible="syncDiffVisible"
      :summary="syncDiffSummary"
      source="sync"
      title="线上 / 线下差异"
      left-label="本地"
      right-label="云端"
      @close="closeSyncDiffPanel"
    >
      <template #actions>
        <div class="btn btn-primary" @click="syncUploadCurrentDict" title="用本地完整覆盖云端">本地 → 云</div>
        <div
          class="btn btn-primary"
          :class="{ disabled: !syncDiffSummary || !syncDiffSummary.hasRemote }"
          @click="syncDownloadCurrentDict"
          title="用云端完整覆盖本地"
        >本地 ← 云</div>
        <div class="btn btn-green" @click="syncCurrentDict" title="把云端独有词条并入本地后再上传">本地 + 云</div>
      </template>
    </DiffModal>

    <!-- 搜索框 -->
    <div class="search-bar">
      <div class="btn btn-primary" @click="applyRime">部署</div>
      <div class="btn btn-primary" @click="reloadCurrentDict">刷新</div>
      <div
        :class="['btn', labelOfSaveBtn === '保存成功' ? 'btn-green' : 'btn-primary']"
        @click="saveCurrentDict"
      >{{ labelOfSaveBtn }}</div>

      <div class="dropdown">
        <div
          class="dropdown-link btn btn-blue"
          v-show="meta.selectedCount > 0"
          @click.capture="toggleFileListDropDown"
        >移动到...</div>
        <div class="dropdown-body" v-show="isShowDropdown">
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
          <div
            class="btn btn-blue shadow ml-1"
            v-if="canConfirmMove"
            @click="moveWordsToTargetDict"
          >确定</div>
        </div>
      </div>

      <div class="input-item">
        <input
          class="word"
          ref="domInputWord"
          @focus="isSearchbarFocused = true"
          @focusout="isSearchbarFocused = false"
          @keyup.enter="enterKeyPressed"
          v-model="word"
          type="text"
          placeholder="*词条"
        />
        <div @click="word = ''" v-show="word" class="btn-clear">
          <img src="/assets/img/delete_white.svg" alt="clear" />
        </div>
        <div class="word-redundancy-list" v-if="wordsRedundancy.length > 0 && isSearchbarFocused">
          <div class="word-redundancy-list-item" v-for="item in wordsRedundancy" :key="item.id">
            <div class="word">{{ item.word }}</div>
            <div class="code">{{ item.code }}</div>
            <div class="origin" :class="{ blue: item.origin !== '当前码表' }">{{ item.origin }}</div>
            <div class="code">权重：{{ item.priority }}</div>
            <div class="code">{{ item.note }}</div>
          </div>
        </div>
      </div>

      <div class="input-item">
        <input
          class="code"
          ref="domInputCode"
          @focus="isSearchbarFocused = true"
          @focusout="isSearchbarFocused = false"
          @keyup.enter="enterKeyPressed"
          v-model="code"
          type="text"
          placeholder="*编码"
        />
        <div @click="code = ''" v-show="code" class="btn-clear">
          <img src="/assets/img/delete_white.svg" alt="clear" />
        </div>
      </div>

      <div class="input-item">
        <input class="priority" @keyup.enter="enterKeyPressed" v-model="priority" type="text" placeholder="权重" />
        <div @click="priority = ''" v-show="priority" class="btn-clear">
          <img src="/assets/img/delete_white.svg" alt="clear" />
        </div>
      </div>

      <div class="input-item">
        <input class="note" @keyup.enter="enterKeyPressed" v-model="note" type="text" placeholder="备注" />
        <div @click="note = ''" v-show="note" class="btn-clear">
          <img src="/assets/img/delete_white.svg" alt="clear" />
        </div>
      </div>

      <div class="btn btn-primary" @click="addNewWord">添加</div>
      <div class="btn btn-primary" @click="search">搜索</div>
      <div class="btn btn-roseo" v-show="meta.selectedCount > 0" @click="deleteSelected">删除</div>
      <p class="notice" v-if="isDictLoading">正在载入码表，请稍候...</p>
      <p class="notice" v-else-if="isSameCodeMode">显示格式：<b>编码</b> - 词条 - 权重 - 备注 - 标识</p>
      <p class="notice" v-else>显示格式：<b>编码</b> - 词条 - 权重 - 备注 - id</p>
    </div>

    <div class="app-container">
      <!-- 文件目录列表 -->
      <div class="schema-list" :style="{ height: `${heightContent}px` }">
        <div
          v-for="file in dropdownFileList"
          :key="file.path"
          :class="['schema-list-item', { active: meta.fileName === file.path }]"
          @click="switchToFile(file)"
        >{{ file.name }}</div>
      </div>

      <!-- 普通模式列表 -->
      <!-- 码表对比视图（类似 Git 左右分栏） -->
      <div
        v-if="compareMeta && compareMeta.active"
        :style="{ height: `${heightContent}px`, minWidth: 0 }"
        class="content"
      >
        <CompareDiffView
          :meta="compareMeta"
          :height="heightContent"
          :item-height="listItemHeight"
          :busy="compareBusy"
          @set-filter="onCompareSetFilter"
          @apply="onCompareApply"
          @apply-batch="onCompareApplyBatch"
          @save-left="saveCurrentDict"
          @save-right="saveCompareRightDict"
        />
      </div>

      <!-- 普通模式列表 -->
      <div v-else-if="!meta.isGroupMode" :style="{ height: `${heightContent}px` }" class="content">
        <div class="list-container" @mouseleave="hoveredSameCode = ''">
          <div class="group">
            <VirtualList
              ref="normalListRef"
              v-if="meta.viewRowCount > 0"
              :total-count="meta.viewRowCount"
              :item-size="listItemHeight"
              :height="heightContent"
              :revision="meta.revision"
              :fetch-slice="fetchSlice"
            >
              <template #default="{ item, rowIndex }">
                <div
                  class="word-item"
                  @mousedown="onWordMouseDown"
                  @mouseenter="onWordMouseEnter(item.code)"
                  @mouseleave="onWordMouseLeave(item.code)"
                  @click="onSelectRow(item, rowIndex, $event)"
                >
                  <div class="checkbox-cell">
                    <div :class="['checkbox-item', { active: item.selected }]"></div>
                  </div>
                  <div title="编码" :class="['code', { 'code-same-hover': isSameCodeHovered(item.code) }]">{{ item.code }}</div>
                  <div :title="item.word" class="word">{{ item.word }}</div>
                  <div title="权重" class="priority">{{ item.priority }}</div>
                  <div title="备注" class="note">{{ item.note }}</div>
                  <div
                    v-if="showIndicatorColumn"
                    :title="item.indicator || '标识'"
                    :class="['indicator', isSameCodeMode ? 'indicator-same-code' : 'indicator-group']"
                  >{{ item.indicator }}</div>
                  <div v-if="!isSameCodeMode" class="id">{{ item.id }}</div>
                  <div v-if="showWordOperations" class="operation">
                    <div v-if="wordOps.moveUpDown" class="up" @click.stop="moveWord(item.id, 'up', false)" title="上移">
                      <img :src="iconUp" alt="上移" />
                    </div>
                    <div v-if="wordOps.moveUpDown" class="down" @click.stop="moveWord(item.id, 'down', false)" title="下移">
                      <img :src="iconDown" alt="下移" />
                    </div>
                    <div v-if="wordOps.swapPriority" class="up" @click.stop="moveWord(item.id, 'up', true)" title="调换权重上移">
                      <img :src="iconUpAlt" alt="调换权重上移" />
                    </div>
                    <div v-if="wordOps.swapPriority" class="down" @click.stop="moveWord(item.id, 'down', true)" title="调换权重下移">
                      <img :src="iconDownAlt" alt="调换权重下移" />
                    </div>
                    <div v-if="wordOps.edit" class="up" @click.stop="openEditWord(item)" title="编辑">
                      <img :src="iconEdit" alt="edit" />
                    </div>
                    <div v-if="wordOps.delete" class="down" @click.stop="deleteSingleWord(item.id)" title="删除">
                      <img :src="iconDelete" alt="delete" />
                    </div>
                  </div>
                </div>
              </template>
            </VirtualList>
          </div>
        </div>
      </div>

      <!-- 分组模式列表 -->
      <div v-else :style="{ height: `${heightContent}px` }" class="content">
        <div class="group-container" :style="{ height: `${heightContent}px` }">
          <div class="catalog-list" :style="{ height: `${heightContent}px` }">
            <div :class="['catalog-item', { active: meta.activeGroupIndex === -1 }]" @click="setGroupId(-1)">
              <div class="catalog-title">全部</div>
            </div>
            <div
              v-for="group in meta.groups"
              :key="group.id"
              :class="['catalog-item', { active: group.index === meta.activeGroupIndex, empty: group.count === 0 }]"
              @click.stop="setGroupId(group.index)"
            >
              <div class="up" @click.stop="moveGroup(group.id, 'up')">
                <img :src="iconUp" alt="move up" />
              </div>
              <div class="catalog-title">
                <span class="catalog-name">{{ group.groupName || '- 未命名 -' }}</span>
                <span v-if="group.count === 0" class="empty-badge">空</span>
              </div>
              <div class="down" @click.stop="moveGroup(group.id, 'down')">
                <img :src="iconDown" alt="move down" />
              </div>
            </div>
          </div>

          <div class="group-list" :style="{ height: `${heightContent}px` }" @mouseleave="hoveredSameCode = ''">
            <VirtualList
              ref="groupListRef"
              v-if="meta.viewRowCount > 0"
              :total-count="meta.viewRowCount"
              :item-size="listItemHeight"
              :header-size="36"
              :header-indices="meta.headerRowIndices"
              :height="heightContent"
              :revision="meta.revision"
              :fetch-slice="fetchSlice"
              class="group-list-scroller"
            >
              <template #default="{ item, rowIndex }">
                <div v-if="item.rowType === 'header'" class="group">
                  <div class="group-header" @contextmenu.prevent="startEditGroup(item)">
                    <template v-if="editingGroupId === item.groupId && item.editable">
                      <input
                        v-model="editingGroupName"
                        @keydown.enter="saveEditGroup(item.groupId)"
                        @keydown.esc="editingGroupId = null"
                      />
                      <div class="operation">
                        <div class="btn btn-sm btn-alt-primary" @click="saveEditGroup(item.groupId)">保存</div>
                      </div>
                    </template>
                    <template v-else>
                      <h3>{{ item.groupName }} <span style="opacity:0.55;font-weight:normal;">({{ item.count }})</span></h3>
                      <div class="operation" v-if="item.editable">
                        <div class="btn btn-sm btn-alt-primary" @click="startEditGroup(item)">编辑</div>
                        <div
                          v-if="meta.activeGroupIndex === -1"
                          class="btn btn-sm btn-alt-primary"
                          @click="addGroupBefore(item.groupIndex)"
                        >添加分组</div>
                        <div class="btn btn-sm btn-alt-roseo" @click="deleteGroup(item.groupId)">删除</div>
                      </div>
                    </template>
                  </div>
                </div>
                <div
                  v-else
                  class="word-item"
                  @mousedown="onWordMouseDown"
                  @mouseenter="onWordMouseEnter(item.code)"
                  @mouseleave="onWordMouseLeave(item.code)"
                  @click="onSelectRow(item, rowIndex, $event)"
                >
                  <div class="checkbox-cell">
                    <div :class="['checkbox-item', { active: item.selected }]"></div>
                  </div>
                  <div title="编码" :class="['code', { 'code-same-hover': isSameCodeHovered(item.code) }]">{{ item.code }}</div>
                  <div :title="item.word" class="word">{{ item.word }}</div>
                  <div title="权重" class="priority">{{ item.priority }}</div>
                  <div title="备注" class="note">{{ item.note }}</div>
                  <div
                    v-if="showIndicatorColumn"
                    :title="item.indicator || '标识'"
                    :class="['indicator', isSameCodeMode ? 'indicator-same-code' : 'indicator-group']"
                  >{{ item.indicator }}</div>
                  <div v-if="!isSameCodeMode" class="id">{{ item.id }}</div>
                  <div v-if="showWordOperations" class="operation">
                    <div v-if="wordOps.moveUpDown" class="up" @click.stop="moveWord(item.id, 'up', false)" title="上移">
                      <img :src="iconUp" alt="上移" />
                    </div>
                    <div v-if="wordOps.moveUpDown" class="down" @click.stop="moveWord(item.id, 'down', false)" title="下移">
                      <img :src="iconDown" alt="下移" />
                    </div>
                    <div v-if="wordOps.swapPriority" class="up" @click.stop="moveWord(item.id, 'up', true)" title="调换权重上移">
                      <img :src="iconUpAlt" alt="调换权重上移" />
                    </div>
                    <div v-if="wordOps.swapPriority" class="down" @click.stop="moveWord(item.id, 'down', true)" title="调换权重下移">
                      <img :src="iconDownAlt" alt="调换权重下移" />
                    </div>
                    <div v-if="wordOps.edit" class="up" @click.stop="openEditWord(item)" title="编辑">
                      <img :src="iconEdit" alt="编辑" />
                    </div>
                    <div v-if="wordOps.delete" class="down" @click.stop="deleteSingleWord(item.id)" title="删除">
                      <img :src="iconDelete" alt="删除" />
                    </div>
                  </div>
                </div>
              </template>
            </VirtualList>
          </div>
        </div>
      </div>

      <!-- 工具面板 -->
      <div class="main-tool" v-show="config.isToolPanelShowing">
        <div class="tool-panel rp-panel" :style="{ height: `${heightContent}px` }">
          <!-- 1. 选中操作 -->
          <section class="rp-section">
            <div class="title rp-title" @click="panelOpen.selection = !panelOpen.selection">
              <span>选中操作<span v-if="meta.selectedCount > 0" class="rp-badge">{{ meta.selectedCount }}</span></span>
              <span class="rp-caret">{{ panelOpen.selection ? '▾' : '▸' }}</span>
            </div>
            <div class="content rp-content" v-show="panelOpen.selection">
              <div :class="['rp-grid', meta.selectedCount > 0 ? 'cols-2' : 'cols-1']">
                <div class="btn btn-green rp-btn" @click="selectAll">全选</div>
                <div v-if="meta.selectedCount > 0" class="btn btn-orange rp-btn" @click="resetInputs">清选</div>
              </div>
              <template v-if="meta.selectedCount > 0">
                <div class="rp-grid cols-2 mt-1">
                  <div class="btn btn-primary rp-btn" @click="correctErrorWords">纠正编码</div>
                  <div
                    :class="['btn btn-blue rp-btn', { disabled: isPinyinAddBusy }]"
                    @click="addSelectionToPinyin"
                  >{{ isPinyinAddBusy ? '添加中...' : '加到拼音' }}</div>
                </div>
                <div class="rp-divider"></div>
                <div class="rp-sublabel">上传到线上扩展词库</div>
                <div class="radio-list">
                  <div
                    v-for="item in categories"
                    :key="item.id"
                    :class="['radio-list-item', { active: item.id === selectedCategoryId }]"
                    @click="selectedCategoryId = item.id"
                  >{{ item.name }}</div>
                </div>
                <div class="d-flex al-center pt-1 pb-1">
                  <input type="checkbox" v-model="isDeleteAfterUpload" id="isDeleteAfterUpload" />
                  <label class="checkbox mr-1" for="isDeleteAfterUpload"></label>
                  <div class="tip">上传后删除本地</div>
                </div>
                <div class="rp-grid cols-1 mt-1">
                  <div class="btn btn-roseo rp-btn" @click="uploadChosenWordsToServer">确定上传</div>
                </div>
              </template>
            </div>
          </section>

          <!-- 2. 云端同步（仅用户词库 / 扩展词库镜像） -->
          <section
            v-if="meta.fileName === USER_DICT_FILE_NAME || meta.fileName === 'wubi86_jidian_extra.dict.yaml'"
            class="rp-section"
          >
            <div class="title rp-title" @click="panelOpen.sync = !panelOpen.sync">
              <span>{{ meta.fileName === USER_DICT_FILE_NAME ? '云端同步' : '云端更新' }}</span>
              <span class="rp-caret">{{ panelOpen.sync ? '▾' : '▸' }}</span>
            </div>
            <div class="content rp-content" v-show="panelOpen.sync">
              <!-- 扩展词库镜像更新 -->
              <div v-if="meta.fileName === 'wubi86_jidian_extra.dict.yaml'" class="rp-grid cols-1">
                <div
                  class="btn btn-primary rp-btn"
                  title="当前词库是线上数据库的镜像，建议直接点此更新而非本地编辑"
                  @click="updateExtraDict"
                >更新线上扩展词库</div>
              </div>

              <!-- 云端同步（仅用户词库） -->
              <template v-if="meta.fileName === USER_DICT_FILE_NAME">
                <div class="rp-sublabel-row">
                  <span class="rp-sublabel">同步状态</span>
                  <div
                    class="rp-inline-check"
                    title="仅此用户词库生效。打开时、保存约 3 秒后、每 10 分钟先检查云端版本，未变化且本地未改时不下载全文；本地删掉且云端未改的词会保持删除并上传；两边都改过的同一条保留本地。"
                  >
                    <input
                      type="checkbox"
                      v-model="config.autoSyncUserDict"
                      id="autoSyncUserDict"
                      @change="onAutoSyncUserDictChange"
                    />
                    <label class="checkbox" for="autoSyncUserDict"></label>
                    <label for="autoSyncUserDict" style="cursor:pointer;">自动</label>
                    <span class="rp-help">?</span>
                  </div>
                </div>
                <div class="rp-meta-line" v-if="!(config.userInfo && config.userInfo.uid)">未登录，请在配置页登录</div>
                <div class="rp-meta-line" v-else-if="dictBackupInfo" :title="`上次同步：${dictBackupInfo.date_update_string}，共 ${dictBackupInfo.word_count} 条`">
                  {{ dictBackupInfo.date_update_string }} · {{ dictBackupInfo.word_count }} 条
                </div>
                <div class="rp-meta-line" v-else>未同步过</div>
                <div class="rp-meta-line" v-if="autoSyncStatus">{{ autoSyncStatus }}</div>

                <div class="rp-grid cols-1 mt-1">
                  <div
                    class="btn btn-green rp-btn"
                    :class="{ disabled: syncDiffLoading }"
                    @click="compareCurrentDictWithRemote"
                  >{{ syncDiffLoading ? '对比中…' : '对比差异后同步' }}</div>
                </div>
                <div class="rp-more-toggle" @click="panelOpen.syncMore = !panelOpen.syncMore">
                  更多同步方式 {{ panelOpen.syncMore ? '▴' : '▾' }}
                </div>
                <div class="rp-grid cols-1 rp-stack" v-show="panelOpen.syncMore">
                  <div class="btn btn-primary rp-btn" @click="syncCurrentDict">本地 + 云：增量添加</div>
                  <div class="btn btn-primary rp-btn" @click="syncUploadCurrentDict">本地 → 云：覆盖云端</div>
                  <div class="btn btn-primary rp-btn" @click="syncDownloadCurrentDict">本地 ← 云：覆盖本地</div>
                </div>
              </template>
            </div>
          </section>

          <!-- 3. 码表对比（默认折叠） -->
          <section class="rp-section">
            <div class="title rp-title" @click="panelOpen.compare = !panelOpen.compare">
              <span>码表对比</span>
              <span class="rp-caret">{{ panelOpen.compare ? '▾' : '▸' }}</span>
            </div>
            <div class="content rp-content" v-show="panelOpen.compare">
              <div class="rp-select-row">
                <select v-model="compareFormat" class="rp-select" title="对比码表格式" @change="onCompareFormatChange">
                  <option value="auto">自动识别</option>
                  <option value="yaml">Rime YAML</option>
                  <option value="wc">一词一码</option>
                  <option value="cw">一码一词</option>
                  <option value="cww">一码多词</option>
                </select>
                <select
                  v-if="compareFormat !== 'yaml'"
                  v-model="compareSeparator"
                  class="rp-select rp-select-sep"
                  title="文本码表分隔符"
                  @change="onCompareFormatChange"
                >
                  <option :value="'\t'">Tab</option>
                  <option :value="' '">空格</option>
                </select>
              </div>
              <div class="rp-meta-line">{{ compareFormatHint }}</div>

              <div class="backup-info rp-compare-info" v-if="compareMeta && compareMeta.active">
                <p :title="compareMeta.rightPath" class="rp-ellipsis">{{ compareMeta.rightName }}</p>
                <p>{{ compareDetectedLabel }}</p>
                <p>差异 {{ compareMeta.totalDiffCount }}（仅左边 {{ compareMeta.onlyLeftCount }} / 仅右边 {{ compareMeta.onlyRightCount }}）</p>
                <p>相同 {{ compareMeta.sameCount }} 条</p>
              </div>

              <div class="rp-grid cols-1 mt-1">
                <div
                  :class="['btn btn-blue rp-btn', { disabled: !meta.loaded || compareBusy }]"
                  @click="pickCompareDict"
                >{{ compareBusy ? '对比中…' : (compareMeta && compareMeta.active ? '切换对比码表' : '选择对比码表') }}</div>
              </div>
              <template v-if="compareMeta && compareMeta.active">
                <div class="rp-grid cols-2 mt-1">
                  <div
                    :class="['btn btn-primary rp-btn', { disabled: compareBusy }]"
                    @click="reloadCompareDict"
                  >重新对比</div>
                  <div
                    :class="['btn rp-btn', compareMeta.rightDirty ? 'btn-green' : 'btn-primary disabled']"
                    @click="compareMeta.rightDirty && saveCompareRightDict()"
                  >保存对比</div>
                </div>
                <div class="rp-grid cols-1 mt-1">
                  <div class="btn btn-roseo rp-btn" @click="closeCompareDict">退出对比</div>
                </div>
              </template>
            </div>
          </section>

          <!-- 3. 查重与查错 -->
          <section class="rp-section">
            <div class="title rp-title" @click="panelOpen.check = !panelOpen.check">
              <span>查重与查错</span>
              <span class="rp-title-right">
                <span
                  v-if="meta.loaded && meta.viewWordCount !== meta.totalCount"
                  class="rp-reset-link"
                  title="退出当前筛选，显示全部词条（不丢失未保存修改）"
                  @click.stop="resetInputs"
                >显示全部</span>
                <span class="rp-caret">{{ panelOpen.check ? '▾' : '▸' }}</span>
              </span>
            </div>
            <div class="content rp-content" v-show="panelOpen.check">
              <div class="rp-sublabel">词条查重 · 全部</div>
              <div class="rp-grid cols-2 mb-1">
                <div class="btn btn-primary rp-btn" @click="checkRepetition(true, true)">单字</div>
                <div class="btn btn-primary rp-btn" @click="checkRepetition(false, true)">词组</div>
              </div>
              <div class="rp-sublabel">词条查重 · 多余部分</div>
              <div class="rp-grid cols-2 mb-1">
                <div class="btn btn-primary rp-btn" @click="checkRepetition(true, false)">单字</div>
                <div class="btn btn-primary rp-btn" @click="checkRepetition(false, false)">词组</div>
              </div>
              <div class="rp-sublabel">编码查重</div>
              <div class="rp-grid cols-2 mb-1">
                <div
                  :class="['btn rp-btn', sameCodeScope === 'any' ? 'btn-blue' : 'btn-primary']"
                  title="同一编码出现 2 条及以上（不限单字/词条）"
                  @click="selectSameCodeScope('any')"
                >全部重码</div>
                <div
                  :class="['btn rp-btn', sameCodeScope === 'single' ? 'btn-blue' : 'btn-primary']"
                  title="同一编码同时包含单字和词条，展开逐层筛选"
                  @click="selectSameCodeScope('single')"
                >与单字同码</div>
              </div>
              <div v-if="sameCodeScope === 'single'" class="rp-cascade mb-1">
                <div class="rp-cascade-label">单字范围</div>
                <div class="rp-grid cols-2 mb-1">
                  <div
                    :class="['btn rp-btn', sameCodeTier === '' ? 'btn-blue' : 'btn-primary']"
                    title="不限常用字，包含词库全部单字"
                    @click="selectSameCodeTier('')"
                  >全部单字</div>
                  <div
                    :class="['btn rp-btn', sameCodeTier === 'all' ? 'btn-blue' : 'btn-primary']"
                    title="常用字 1–1500"
                    @click="selectSameCodeTier('all')"
                  >全1500</div>
                </div>
                <div class="rp-grid cols-3 rp-grid-tight">
                  <div
                    v-for="item in COMMON_CHAR_TIERS"
                    :key="item.value"
                    :class="['btn rp-btn', sameCodeTier === item.value ? 'btn-blue' : 'btn-primary']"
                    :title="item.title"
                    @click="selectSameCodeTier(item.value)"
                  >{{ item.label }}</div>
                </div>

                <div class="rp-cascade">
                  <div class="rp-cascade-label">先后顺序</div>
                  <div class="rp-grid cols-3 rp-grid-tight">
                    <div
                      v-for="item in COMMON_ORDER_MODES"
                      :key="item.value"
                      :class="['btn rp-btn', sameCodeOrder === item.value ? 'btn-blue' : 'btn-primary']"
                      :title="item.title"
                      @click="selectSameCodeOrder(item.value)"
                    >{{ item.label }}</div>
                  </div>

                  <div v-if="sameCodeOrder === 'phraseFirst'" class="rp-cascade">
                    <div
                      class="rp-inline-check"
                      title="过滤掉已有更短编码且单字已在词条前的同码组"
                    >
                      <input
                        type="checkbox"
                        v-model="onlyWithoutShorter"
                        id="onlyWithoutShorter"
                        @change="runSameCodeFilter"
                      />
                      <label class="checkbox" for="onlyWithoutShorter"></label>
                      <label for="onlyWithoutShorter" style="cursor:pointer;">仅看无更短前置</label>
                    </div>
                  </div>
                </div>
              </div>
              <div class="rp-sublabel">编码查错</div>
              <div class="rp-grid cols-2">
                <div class="btn btn-primary rp-btn" @click="checkErrorWords(true)">单字查错</div>
                <div class="btn btn-primary rp-btn" @click="checkErrorWords(false)">词组查错</div>
              </div>
            </div>
          </section>

          <!-- 4. 整理与工具 -->
          <section class="rp-section">
            <div class="title rp-title" @click="panelOpen.tools = !panelOpen.tools">
              <span>整理与工具</span>
              <span class="rp-caret">{{ panelOpen.tools ? '▾' : '▸' }}</span>
            </div>
            <div class="content rp-content" v-show="panelOpen.tools">
              <div class="rp-grid cols-2 rp-stack-grid">
                <div class="btn btn-primary rp-btn" @click="sortDict">排序词条</div>
                <div class="btn btn-primary rp-btn" @click="addCommonPriority">通用权重</div>
                <div class="btn btn-primary rp-btn" @click="openCurrentYaml">编辑源文件</div>
                <div class="btn btn-blue rp-btn" @click="openToolWindow">批处理工具</div>
              </div>
            </div>
          </section>
        </div>
      </div>
    </div>

    <!-- FOOTER -->
    <div class="footer">
      <div class="footer-left">
        <div class="info-list">
          <div class="count">总<span class="number">{{ meta.totalCount }}</span></div>
          <div class="count" v-if="meta.totalCount !== meta.viewWordCount">显<span class="number">{{ meta.viewWordCount }}</span></div>
          <div class="count">选<span class="number">{{ meta.selectedCount }}</span></div>
        </div>
        <div class="link-list">
          <div class="link origin" @click="openCurrentYaml">{{ meta.fileName }}</div>
        </div>
      </div>
      <div class="footer-right">
        <div class="tip" :title="tipDisplayText">{{ tipDisplayText }}</div>
        <div class="footer-icon" title="关闭工具面板" v-if="config.isToolPanelShowing" @click="toggleToolPanel(false)">
          <img src="/assets/img/tool_panel_close.png" alt="close" />
        </div>
        <div class="footer-icon" title="开启工具面板" v-else @click="toggleToolPanel(true)">
          <img src="/assets/img/tool_panel_open.png" alt="open" />
        </div>
      </div>
    </div>
</template>

<script setup>
import { ref, computed, watch, onMounted, onBeforeUnmount } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import VirtualList from '../../components/VirtualList.vue'
import EditWordModal from '../../components/EditWordModal.vue'
import DiffModal from '../../components/DiffModal.vue'
import CompareDiffView from '../../components/CompareDiffView.vue'
import { applyAppearance, getListItemMetrics, systemPrefersDark } from '../../utils/appearance'
import { useTips } from '../../utils/useTips'
import { dateFormatter, emptySessionMeta, parseErrorMessage, shakeDomFocus } from '../../utils/helpers'
import {
  AUTO_SYNC_AFTER_SAVE_MS,
  AUTO_SYNC_INTERVAL_MS,
  DEFAULT_CONFIG,
  DEFAULT_WORD_OPERATIONS,
  USER_DICT_FILE_NAME,
} from '../../utils/constants'

const { tipDisplayText, showTip, setProgressTip, clearProgressTip, clearTips } = useTips()

const config = ref({ ...DEFAULT_CONFIG })
const listItemHeight = computed(() => getListItemMetrics(config.value.fontSize).itemHeight)
const wordOps = computed(() => ({ ...DEFAULT_WORD_OPERATIONS, ...(config.value.wordOperations || {}) }))
const showWordOperations = computed(() => (
  wordOps.value.moveUpDown || wordOps.value.swapPriority || wordOps.value.edit || wordOps.value.delete
))
const isSysDark = ref(systemPrefersDark())
const meta = ref(emptySessionMeta())
const rawFileList = ref([])
const isDictLoading = ref(false)
const compareMeta = ref(null)
const compareBusy = ref(false)
const compareFormat = ref('auto')
const compareSeparator = ref('\t')
const panelOpen = ref({
  selection: true,
  sync: true,
  syncMore: false,
  compare: false,
  check: true,
  tools: true,
})

const COMMON_CHAR_TIERS = [
  { value: 'top500', label: '前500', title: '常用字 1–500' },
  { value: 'mid500', label: '中500', title: '常用字 501–1000' },
  { value: 'tail500', label: '后500', title: '常用字 1001–1500' },
]
const COMMON_ORDER_MODES = [
  { value: 'all', label: '不限', title: '单字与词条同码（不限先后）' },
  { value: 'singleFirst', label: '字在前', title: '同码下目标单字均排在词条前面' },
  { value: 'phraseFirst', label: '词在前', title: '同码下存在词条排在目标单字前面' },
]
const sameCodeScope = ref('') // '' | 'any' | 'single'
const sameCodeTier = ref('') // '' | 'all' | 'top500' | 'mid500' | 'tail500'
const sameCodeOrder = ref('all') // 'all' | 'singleFirst' | 'phraseFirst'
const onlyWithoutShorter = ref(false)
const isSameCodeMode = computed(() => sameCodeScope.value !== '')
const isIndicatorListMode = ref(false)
const hoveredSameCode = ref('')
const showIndicatorColumn = computed(() => isSameCodeMode.value || (isIndicatorListMode.value && meta.value.isGroupMode))

function clearSameCodeState() {
  sameCodeScope.value = ''
  sameCodeTier.value = ''
  sameCodeOrder.value = 'all'
  onlyWithoutShorter.value = false
  isIndicatorListMode.value = false
  hoveredSameCode.value = ''
}

function onWordMouseEnter(wordCode) {
  if (isSameCodeMode.value && wordCode) {
    hoveredSameCode.value = wordCode
  }
}

function onWordMouseLeave(wordCode) {
  if (hoveredSameCode.value === wordCode) {
    hoveredSameCode.value = ''
  }
}

function isSameCodeHovered(wordCode) {
  return isSameCodeMode.value && Boolean(wordCode) && hoveredSameCode.value === wordCode
}

const COMPARE_FMT_LABELS = {
  yaml: 'Rime YAML',
  wc: '一词一码',
  cw: '一码一词',
  cww: '一码多词',
}

const compareDetectedLabel = computed(() => {
  const m = compareMeta.value
  if (!m) return ''
  const fmt = COMPARE_FMT_LABELS[m.rightFormat] || m.rightFormat
  const sep = m.rightIsYaml ? '' : (m.rightSeparator === ' ' ? ' / 空格' : ' / Tab')
  const skip = m.skippedHeaderLines > 0 ? ` · 去头 ${m.skippedHeaderLines} 行` : ''
  return `${fmt}${sep}${skip}`
})

const compareFormatHint = computed(() => {
  const sepLabel = compareSeparator.value === ' ' ? '空格' : 'Tab'
  switch (compareFormat.value) {
    case 'yaml':
      return '词条 + Tab + 编码（含权重/备注）'
    case 'wc':
      return `词条 + ${sepLabel} + 编码`
    case 'cw':
      return `编码 + ${sepLabel} + 词条`
    case 'cww':
      return `编码 + ${sepLabel} + 词1 + 词2...`
    default:
      return `YAML 自动；文本 词条+${sepLabel}+编码`
  }
})
const heightContent = ref(window.innerHeight - 74)

const domInputWord = ref(null)
const domInputCode = ref(null)
const normalListRef = ref(null)
const groupListRef = ref(null)

const word = ref('')
const code = ref('')
const priority = ref('')
const note = ref('')
const wordsRedundancy = ref([])
const isSearchbarFocused = ref(false)
const labelOfSaveBtn = ref('保存')

const isShowDropdown = ref(false)
const dropdownActiveFileIndex = ref(-1)
const dropdownActiveGroupIndex = ref(-1)
const targetDict = ref(null)

const wordEditing = ref(null)
const editingGroupId = ref(null)
const editingGroupName = ref('')

const syncDiffVisible = ref(false)
const syncDiffLoading = ref(false)
const syncDiffSummary = ref(null)
const isPinyinAddBusy = ref(false)

const categories = ref([])
const selectedCategoryId = ref(10)
const dictBackupInfo = ref(null)
const isDeleteAfterUpload = ref(false)
const autoSyncStatus = ref('')
let autoSyncRunning = false
let autoSyncInterval = null
let autoSyncDebounce = null
let codeDebounceTimer = null
let lastChosenRowIndex = null
let lastChosenGroupIndex = null
let unlistenConfig = null
let unlistenFocus = null
let mediaQuery = null
let onMediaChange = null

const isDarkTheme = computed(() => {
  if (config.value.theme === 'black') return true
  if (config.value.theme === 'white') return false
  return isSysDark.value
})

const iconUp = computed(() => (isDarkTheme.value ? '/assets/img/up_white.svg' : '/assets/img/up.svg'))
const iconDown = computed(() => (isDarkTheme.value ? '/assets/img/down_white.svg' : '/assets/img/down.svg'))
const iconUpAlt = computed(() => (isDarkTheme.value ? '/assets/img/up_white.svg' : '/assets/img/up_alt.svg'))
const iconDownAlt = computed(() => (isDarkTheme.value ? '/assets/img/down_white.svg' : '/assets/img/down_alt.svg'))
const iconEdit = computed(() => (isDarkTheme.value ? '/assets/img/edit_white.svg' : '/assets/img/edit.svg'))
const iconDelete = computed(() => (isDarkTheme.value ? '/assets/img/delete_white.svg' : '/assets/img/delete.svg'))

const fileNameListMap = computed(() => {
  const m = new Map()
  for (const item of config.value.fileNameList || []) {
    m.set(item.path, item.name)
  }
  return m
})

const dropdownFileList = computed(() => {
  const custom = fileNameListMap.value
  return rawFileList.value
    .map(f => ({ name: custom.get(f.path) || f.name, path: f.path }))
    .sort((a, b) => (a.name > b.name ? 1 : -1))
})

const moveTargetFileList = computed(() => {
  const mainName = config.value.mainDictFileName
  const curName = meta.value.fileName
  return dropdownFileList.value.filter(item => {
    if (item.path === curName) return true
    return !mainName || item.path !== mainName
  })
})

const canConfirmMove = computed(() => {
  if (!targetDict.value) return false
  if (targetDict.value.isGroupMode) return dropdownActiveGroupIndex.value !== -1
  return dropdownActiveFileIndex.value !== -1
})

function fetchSlice(offset, limit) {
  return invoke('get_view_slice', { session: 'main', offset, limit })
}

function resetScroll() {
  normalListRef.value?.resetScroll()
  groupListRef.value?.resetScroll()
}

async function refreshFileList() {
  rawFileList.value = await invoke('get_file_list')
}

let dictLoadingTimer = null
let loadDictSeq = 0

async function loadDict(fileName = null) {
  const seq = ++loadDictSeq
  if (dictLoadingTimer) clearTimeout(dictLoadingTimer)
  dictLoadingTimer = setTimeout(() => {
    if (seq === loadDictSeq) isDictLoading.value = true
  }, 150)
  try {
    const nextMeta = await invoke('load_main_dict_file', { fileName })
    if (seq !== loadDictSeq) return
    meta.value = nextMeta
    compareMeta.value = null
    clearSameCodeState()
    word.value = ''
    lastChosenRowIndex = null
    lastChosenGroupIndex = null
    resetScroll()
    checkFileBackupExistence()
    if (meta.value.fileName === USER_DICT_FILE_NAME) {
      scheduleAutoSync(2000)
    } else {
      syncDiffVisible.value = false
      panelOpen.value.syncMore = false
      autoSyncStatus.value = ''
    }
  } catch (err) {
    if (seq !== loadDictSeq) return
    showTip(parseErrorMessage(err, '载入码表失败'), 4000)
  } finally {
    if (seq === loadDictSeq) {
      if (dictLoadingTimer) {
        clearTimeout(dictLoadingTimer)
        dictLoadingTimer = null
      }
      isDictLoading.value = false
    }
  }
}

function confirmDiscardCompareRight() {
  if (compareMeta.value && compareMeta.value.rightDirty) {
    return window.confirm(`对比码表「${compareMeta.value.rightName}」有未保存的修改，确定放弃吗？`)
  }
  return true
}

function switchToFile(file) {
  if (!confirmDiscardCompareRight()) return
  loadDict(file.path)
}

function reloadCurrentDict() {
  if (!confirmDiscardCompareRight()) return
  loadDict(meta.value.fileName || null)
}

async function pickCompareDict() {
  if (!meta.value.loaded || compareBusy.value) return
  if (!confirmDiscardCompareRight()) return
  try {
    const selected = await openDialog({
      title: '选择要对比的码表文件',
      multiple: false,
      filters: [
        { name: '码表文件', extensions: ['yaml', 'yml', 'txt'] },
        { name: '所有文件', extensions: ['*'] },
      ],
    })
    if (!selected || typeof selected !== 'string') return
    await startCompareDict(selected)
  } catch (err) {
    showTip(parseErrorMessage(err, '选择对比码表失败'), 4000)
  }
}

async function startCompareDict(otherPath) {
  compareBusy.value = true
  try {
    compareMeta.value = await invoke('main_compare_start', {
      otherPath,
      format: compareFormat.value,
      separator: compareSeparator.value,
    })
    const extra = compareMeta.value.skippedHeaderLines > 0
      ? `，${compareDetectedLabel.value}`
      : ''
    showTip(`对比完成：共 ${compareMeta.value.totalDiffCount} 处差异（${compareMeta.value.elapsedMs} ms${extra}）`, 3000)
  } catch (err) {
    showTip(parseErrorMessage(err, '码表对比失败'), 4000)
  } finally {
    compareBusy.value = false
  }
}

async function onCompareFormatChange() {
  if (!compareMeta.value || !compareMeta.value.active || compareBusy.value) return
  if (!confirmDiscardCompareRight()) {
    compareFormat.value = compareMeta.value.rightFormat || 'auto'
    compareSeparator.value = compareMeta.value.rightSeparator || '\t'
    return
  }
  await startCompareDict(compareMeta.value.rightPath)
}

async function reloadCompareDict() {
  if (!compareMeta.value || compareBusy.value) return
  if (!confirmDiscardCompareRight()) return
  await startCompareDict(compareMeta.value.rightPath)
}

async function onCompareSetFilter({ filter, query }) {
  if (!compareMeta.value) return
  try {
    compareMeta.value = await invoke('main_compare_set_filter', { filter, query })
  } catch (err) {
    showTip(parseErrorMessage(err, '筛选失败'), 3000)
  }
}

async function onCompareApply({ kind, key, action }) {
  if (!compareMeta.value || compareBusy.value) return
  try {
    compareMeta.value = await invoke('main_compare_apply', { kind, key, action })
  } catch (err) {
    showTip(parseErrorMessage(err, '同步词条失败'), 3000)
  }
}

async function onCompareApplyBatch(direction) {
  if (!compareMeta.value || compareBusy.value) return
  const label = direction === 'toLeft' ? '将当前筛选结果中的右侧词条全部合并/覆盖到当前码表' : '将当前筛选结果中的左侧词条全部合并/覆盖到对比码表'
  if (!window.confirm(`确定要${label}吗？（共涉及最多 ${compareMeta.value.filteredCount} 项，保存前不会写入磁盘）`)) {
    return
  }
  compareBusy.value = true
  try {
    compareMeta.value = await invoke('main_compare_apply_batch', { direction })
    showTip('批量同步完成', 2000)
  } catch (err) {
    showTip(parseErrorMessage(err, '批量同步失败'), 4000)
  } finally {
    compareBusy.value = false
  }
}

async function saveCompareRightDict() {
  if (!compareMeta.value || compareBusy.value) return
  compareBusy.value = true
  try {
    compareMeta.value = await invoke('main_compare_save_right')
    showTip(`已保存对比码表：${compareMeta.value.rightName}`, 2000)
  } catch (err) {
    showTip(parseErrorMessage(err, '保存对比码表失败'), 4000)
  } finally {
    compareBusy.value = false
  }
}

async function closeCompareDict() {
  if (!compareMeta.value) return
  if (!confirmDiscardCompareRight()) return
  try {
    meta.value = await invoke('main_compare_close')
  } catch (err) {
    showTip(parseErrorMessage(err, '退出对比失败'), 3000)
  } finally {
    compareMeta.value = null
  }
}

async function saveCurrentDict(silent = false) {
  if (!meta.value.loaded) return
  if (!silent) labelOfSaveBtn.value = '保存中...'
  try {
    const res = await invoke('save_main_dict')
    if (compareMeta.value) {
      compareMeta.value = { ...compareMeta.value, leftDirty: false }
    }
    if (!silent) {
      labelOfSaveBtn.value = '保存成功'
      setTimeout(() => {
        labelOfSaveBtn.value = '保存'
      }, 2000)
    }
    if (res.fileName === USER_DICT_FILE_NAME) {
      scheduleAutoSync(AUTO_SYNC_AFTER_SAVE_MS)
    }
  } catch (err) {
    if (!silent) labelOfSaveBtn.value = '保存'
    showTip(parseErrorMessage(err, '保存失败'), 4000)
  }
}

async function applyRime() {
  const res = await invoke('apply_rime_cmd')
  if (res && res.message) showTip(res.message, res.success ? 2000 : 4000)
}

function onWordMouseDown(e) {
  if (e.shiftKey) e.preventDefault()
}

async function onSelectRow(item, rowIndex, event) {
  if (event.shiftKey) {
    if (lastChosenRowIndex !== null && lastChosenGroupIndex === item.groupIndex) {
      meta.value = await invoke('select_range', {
        session: 'main',
        fromRow: lastChosenRowIndex,
        toRow: rowIndex,
      })
    } else {
      showTip('请先在当前分组内点击一条词条，再按住 Shift 连选')
    }
    lastChosenRowIndex = null
    lastChosenGroupIndex = null
  } else {
    const wasSelected = item.selected
    meta.value = await invoke('select_toggle', { session: 'main', wordId: item.id })
    if (wasSelected) {
      lastChosenRowIndex = null
      lastChosenGroupIndex = null
    } else {
      lastChosenRowIndex = rowIndex
      lastChosenGroupIndex = item.groupIndex
    }
  }
}

async function selectAll() {
  meta.value = await invoke('select_all', { session: 'main' })
}

async function resetInputs() {
  word.value = ''
  code.value = ''
  clearSameCodeState()
  lastChosenRowIndex = null
  lastChosenGroupIndex = null
  meta.value = await invoke('refresh_view', { session: 'main' })
  clearTips()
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
    clearSameCodeState()
    meta.value = await invoke('add_word', {
      session: 'main',
      word: word.value,
      code: code.value,
      priority: priority.value,
      note: note.value,
    })
    if (config.value.autoDeployOnAdd) {
      await saveCurrentDict()
    }
  } catch (err) {
    showTip(parseErrorMessage(err))
  }
}

async function search() {
  clearSameCodeState()
  lastChosenRowIndex = null
  lastChosenGroupIndex = null
  meta.value = await invoke('search_words', {
    session: 'main',
    code: code.value,
    word: word.value,
  })
  resetScroll()
}

function enterKeyPressed() {
  if (config.value.enterKeyBehavior === 'search') search()
  else if (config.value.enterKeyBehavior === 'add') addNewWord()
}

async function deleteSingleWord(wordId) {
  clearSameCodeState()
  meta.value = await invoke('delete_word', { session: 'main', wordId })
  if (config.value.autoDeployOnDelete) await saveCurrentDict()
}

async function deleteSelected() {
  clearSameCodeState()
  meta.value = await invoke('delete_selected', { session: 'main' })
  lastChosenRowIndex = null
  lastChosenGroupIndex = null
  if (config.value.autoDeployOnDelete) await saveCurrentDict()
}

async function moveWord(wordId, direction, switchPriority) {
  const res = await invoke('move_word', { session: 'main', wordId, direction, switchPriority })
  meta.value = res.meta
  if (res.message) showTip(res.message)
}

function openEditWord(item) {
  wordEditing.value = { ...item }
}

async function confirmEditWord(draft) {
  meta.value = await invoke('update_word', {
    session: 'main',
    id: draft.id,
    word: draft.word,
    code: draft.code,
    priority: draft.priority,
    note: draft.note,
  })
  wordEditing.value = null
  if (config.value.autoDeployOnEdit) await saveCurrentDict()
}

async function setGroupId(groupIndex) {
  editingGroupId.value = null
  clearSameCodeState()
  meta.value = await invoke('set_active_group', { session: 'main', groupIndex })
  resetScroll()
}

function startEditGroup(item) {
  if (!item.editable) return
  editingGroupId.value = item.groupId
  editingGroupName.value = item.groupName
}

async function saveEditGroup(groupId) {
  meta.value = await invoke('rename_group', { groupId, name: editingGroupName.value })
  editingGroupId.value = null
}

async function addGroupBefore(groupIndex) {
  meta.value = await invoke('add_group_before', { groupIndex })
}

async function deleteGroup(groupId) {
  meta.value = await invoke('delete_group', { groupId })
}

async function moveGroup(groupId, direction) {
  meta.value = await invoke('move_group', { groupId, direction })
}

async function sortDict() {
  clearSameCodeState()
  meta.value = await invoke('sort_dict', { session: 'main' })
  showTip('排序完成')
}

async function addCommonPriority() {
  clearSameCodeState()
  meta.value = await invoke('add_common_priority', { session: 'main' })
  showTip('已添加通用权重')
}

async function checkRepetition(filterSingle, withAll) {
  clearSameCodeState()
  isIndicatorListMode.value = meta.value.isGroupMode
  meta.value = await invoke('check_repetition', { session: 'main', filterSingle, withAll })
  resetScroll()
}

const TIER_LABELS = {
  all: '全1500',
  top500: '前500',
  mid500: '中500',
  tail500: '后500',
}

async function runSameCodeFilter() {
  if (!sameCodeScope.value) return
  isIndicatorListMode.value = false
  hoveredSameCode.value = ''
  const isAny = sameCodeScope.value === 'any'
  const mode = isAny ? 'any' : sameCodeOrder.value
  const commonTier = !isAny && sameCodeTier.value ? sameCodeTier.value : null
  const withoutShorter = !isAny && mode === 'phraseFirst' && onlyWithoutShorter.value
  meta.value = await invoke('check_same_code_with_single', {
    session: 'main',
    mode,
    commonTier,
    onlyWithoutShorter: withoutShorter,
  })
  resetScroll()
  const parts = [isAny ? '全部重码' : '与单字同码']
  if (commonTier) parts.push(TIER_LABELS[commonTier] || commonTier)
  if (!isAny && mode !== 'all') {
    parts.push(mode === 'singleFirst' ? '字在前' : '词在前')
  }
  if (withoutShorter) parts.push('仅无更短前置')
  const title = parts.join(' · ')
  showTip(meta.value.viewWordCount > 0 ? `${title}：共 ${meta.value.viewWordCount} 条` : `${title}：未找到`, 2500)
}

async function selectSameCodeScope(scope) {
  if (sameCodeScope.value !== scope) {
    sameCodeScope.value = scope
    sameCodeTier.value = ''
    sameCodeOrder.value = 'all'
    onlyWithoutShorter.value = false
  }
  await runSameCodeFilter()
}

async function selectSameCodeTier(tier) {
  sameCodeTier.value = tier
  await runSameCodeFilter()
}

async function selectSameCodeOrder(order) {
  sameCodeOrder.value = order
  if (order !== 'phraseFirst') {
    onlyWithoutShorter.value = false
  }
  await runSameCodeFilter()
}

async function checkErrorWords(single) {
  clearSameCodeState()
  isIndicatorListMode.value = meta.value.isGroupMode
  meta.value = await invoke('check_error_words', { session: 'main', single })
  resetScroll()
}

async function correctErrorWords() {
  const res = await invoke('correct_selected_words', { session: 'main' })
  meta.value = res.meta
  showTip(`纠正 ${res.corrected} 个，无法识别 ${res.failed} 个`)
}

async function toggleFileListDropDown() {
  if (isShowDropdown.value) {
    resetDropList()
    return
  }
  if (meta.value.isGroupMode) {
    const idx = moveTargetFileList.value.findIndex(f => f.path === meta.value.fileName)
    if (idx !== -1) {
      await setDropdownActiveIndex(idx)
    }
  }
  isShowDropdown.value = true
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
      session: 'main',
      groupIndex: dropdownActiveGroupIndex.value,
    })
    clearSameCodeState()
    showTip('移动成功')
    resetDropList()
  } catch (err) {
    showTip(parseErrorMessage(err))
  }
}

function resetDropList() {
  isShowDropdown.value = false
  dropdownActiveFileIndex.value = -1
  dropdownActiveGroupIndex.value = -1
  targetDict.value = null
}

async function addSelectionToPinyin() {
  if (isPinyinAddBusy.value) return
  isPinyinAddBusy.value = true
  setProgressTip('正在转换并写入拼音词库...')
  try {
    const report = await invoke('add_selection_to_pinyin')
    if (report.addedCount === 0) {
      if (report.failed.length) showTip(`无法生成拼音：${report.failed.join('、')}`)
      else if (report.skipped.length) showTip(`词条已存在于拼音词库：${report.skipped.join('、')}`)
    } else {
      let msg = `已添加 ${report.addedCount} 条到拼音词库`
      if (report.skipped.length) msg += `，跳过 ${report.skipped.length} 条已存在`
      if (report.failed.length) msg += `，${report.failed.length} 条无法生成拼音`
      showTip(msg)
    }
  } catch (err) {
    showTip(parseErrorMessage(err, '添加到拼音词库失败'), 4000)
  } finally {
    isPinyinAddBusy.value = false
    clearProgressTip()
  }
}

async function openCurrentYaml() {
  if (!meta.value.fileName) return
  try {
    await invoke('open_dict_outside', { fileName: meta.value.fileName })
  } catch (err) {
    showTip(parseErrorMessage(err))
  }
}

async function toggleToolPanel(show) {
  config.value.isToolPanelShowing = show
  config.value = await invoke('save_config', { config: config.value })
}

function openToolWindow() {
  invoke('open_window', { label: 'tool' })
}

// ==================== Sync & Portal ====================

function ensureLoggedIn() {
  const u = config.value.userInfo
  if (u && u.token && u.uid) return true
  showTip('未登录，请先前往配置页面登录')
  return false
}

async function checkFileBackupExistence() {
  const u = config.value.userInfo
  if (!u || !u.token || meta.value.fileName !== USER_DICT_FILE_NAME) {
    dictBackupInfo.value = null
    return
  }
  try {
    const res = await invoke('api_request', {
      method: 'POST',
      path: 'dict/check-backup-exist',
      body: { fileName: meta.value.fileName },
    })
    if (res.data) {
      dictBackupInfo.value = {
        ...res.data,
        date_init_string: dateFormatter(res.data.date_init),
        date_update_string: dateFormatter(res.data.date_update),
      }
    } else {
      dictBackupInfo.value = null
    }
  } catch {
    // ignore
  }
}

async function getOnlineCategories() {
  if (!config.value.userInfo || !config.value.userInfo.token) return
  try {
    const res = await invoke('api_request', { method: 'GET', path: 'category/list' })
    categories.value = Array.isArray(res.data) ? res.data : []
  } catch {
    // ignore
  }
}

async function uploadChosenWordsToServer() {
  if (!ensureLoggedIn()) return
  try {
    const res = await invoke('upload_selected_words', {
      categoryId: selectedCategoryId.value,
      deleteAfter: isDeleteAfterUpload.value,
    })
    let msg = `添加 ${res.data?.addedCount || 0} 条`
    if (res.data?.existCount > 0) msg += `，已存在词条 ${res.data.existCount} 条`
    showTip([res.message, msg])
    if (res.meta) {
      meta.value = res.meta
      if (config.value.autoDeployOnDelete) await saveCurrentDict()
    }
  } catch (err) {
    showTip(parseErrorMessage(err, '上传失败'), 4000)
  }
}

async function updateExtraDict() {
  if (!ensureLoggedIn()) return
  setProgressTip('正在下载线上扩展词库...')
  try {
    meta.value = await invoke('update_extra_dict')
    clearSameCodeState()
    resetScroll()
    showTip('已更新并保存扩展词库文件')
  } catch (err) {
    showTip(parseErrorMessage(err, '更新扩展词库失败'), 4000)
  } finally {
    clearProgressTip()
  }
}

function closeSyncDiffPanel() {
  syncDiffVisible.value = false
  syncDiffLoading.value = false
}

async function compareCurrentDictWithRemote() {
  if (!ensureLoggedIn()) return
  if (!meta.value.loaded) {
    showTip('请先载入码表文件')
    return
  }
  syncDiffLoading.value = true
  syncDiffVisible.value = false
  try {
    const summary = await invoke('sync_compare_remote')
    syncDiffSummary.value = summary
    syncDiffVisible.value = true
    if (!summary.hasRemote) showTip('云端尚无该词库备份')
    else if (summary.isIdentical) showTip('本地与云端一致')
  } catch (err) {
    showTip(parseErrorMessage(err, '拉取云端词库失败'), 4000)
  } finally {
    syncDiffLoading.value = false
  }
}

async function syncUploadCurrentDict() {
  if (!ensureLoggedIn()) return
  try {
    await invoke('sync_upload', { baseRevision: null })
    closeSyncDiffPanel()
    checkFileBackupExistence()
    showTip('上传成功')
  } catch (err) {
    showTip(parseErrorMessage(err, '上传失败'), 4000)
  }
}

async function syncDownloadCurrentDict() {
  if (!ensureLoggedIn()) return
  try {
    const res = await invoke('sync_download_overwrite', { useCached: syncDiffVisible.value })
    closeSyncDiffPanel()
    if (!res) {
      showTip('该词库未同步过')
    } else {
      meta.value = res
      clearSameCodeState()
      resetScroll()
      showTip('已用云端覆盖本地（请保存）')
    }
  } catch (err) {
    showTip(parseErrorMessage(err, '下载失败'), 4000)
  }
}

async function syncCurrentDict() {
  if (!ensureLoggedIn()) return
  try {
    const res = await invoke('sync_increase', { useCached: syncDiffVisible.value })
    meta.value = res.meta
    clearSameCodeState()
    closeSyncDiffPanel()
    checkFileBackupExistence()
    if (!res.hadRemote) showTip('该词库以前未同步过，已上传')
    else showTip(`本地新增 ${res.added} 条记录，已上传`)
  } catch (err) {
    showTip(parseErrorMessage(err, '同步失败'), 4000)
  }
}

function shouldAutoSync() {
  const u = config.value.userInfo
  return Boolean(config.value.autoSyncUserDict && meta.value.fileName === USER_DICT_FILE_NAME && u && u.uid)
}

async function onAutoSyncUserDictChange() {
  config.value = await invoke('save_config', { config: config.value })
  ensureAutoSyncSchedule()
}

function ensureAutoSyncSchedule() {
  if (config.value.autoSyncUserDict) {
    if (!autoSyncInterval) {
      autoSyncInterval = setInterval(runAutoSync, AUTO_SYNC_INTERVAL_MS)
      scheduleAutoSync(500)
    }
  } else if (autoSyncInterval) {
    clearInterval(autoSyncInterval)
    autoSyncInterval = null
    if (autoSyncDebounce) {
      clearTimeout(autoSyncDebounce)
      autoSyncDebounce = null
    }
    autoSyncStatus.value = ''
  }
}

function scheduleAutoSync(delay) {
  if (!shouldAutoSync()) return
  if (autoSyncDebounce) clearTimeout(autoSyncDebounce)
  autoSyncDebounce = setTimeout(() => {
    autoSyncDebounce = null
    runAutoSync()
  }, delay)
}

async function runAutoSync() {
  if (!shouldAutoSync() || autoSyncRunning) return
  autoSyncRunning = true
  autoSyncStatus.value = '正在同步…'
  try {
    const res = await invoke('run_auto_sync_user_dict')
    autoSyncStatus.value = res.status || ''
    if (res.meta) meta.value = res.meta
    checkFileBackupExistence()
  } catch (err) {
    autoSyncStatus.value = `自动同步失败：${parseErrorMessage(err)}`
  } finally {
    autoSyncRunning = false
  }
}

// ==================== Watchers & Lifecycle ====================

watch(code, (val) => {
  const clean = val.replace(/[^A-Za-z ]/g, '')
  if (clean !== val) {
    code.value = clean
    return
  }
  if (codeDebounceTimer) clearTimeout(codeDebounceTimer)
  codeDebounceTimer = setTimeout(async () => {
    if (!clean) {
      wordsRedundancy.value = []
      return
    }
    wordsRedundancy.value = await invoke('get_words_redundancy', { code: clean })
  }, 200)
})

watch(word, async (val) => {
  if (/[a-z]/i.test(val)) return
  if (!val) {
    code.value = ''
    return
  }
  code.value = await invoke('decode_word_cmd', { word: val })
})

watch(
  () => meta.value.selectedCount,
  (n) => {
    if (n === 0) resetDropList()
  }
)

function onResize() {
  heightContent.value = window.innerHeight - 74
}

function onKeydown(event) {
  if (event.key === 's' && (event.ctrlKey || event.metaKey)) {
    event.preventDefault()
    saveCurrentDict()
  } else if (event.key === 'ArrowDown' && meta.value.singleSelectedId !== null) {
    event.preventDefault()
    moveWord(meta.value.singleSelectedId, 'down', false)
  } else if (event.key === 'ArrowUp' && meta.value.singleSelectedId !== null) {
    event.preventDefault()
    moveWord(meta.value.singleSelectedId, 'up', false)
  }
}

onMounted(async () => {
  setTimeout(onResize, 150)
  window.addEventListener('resize', onResize)
  window.addEventListener('keydown', onKeydown)

  if (window.matchMedia) {
    mediaQuery = window.matchMedia('(prefers-color-scheme: dark)')
    onMediaChange = (e) => {
      isSysDark.value = e.matches
    }
    isSysDark.value = mediaQuery.matches
    mediaQuery.addEventListener('change', onMediaChange)
  }

  config.value = await invoke('get_config')
  applyAppearance(config.value)
  await refreshFileList()
  await loadDict(null)
  getOnlineCategories()
  ensureAutoSyncSchedule()

  unlistenConfig = await listen('config-updated', async (event) => {
    const prevUid = config.value.userInfo?.uid
    const prevBase = config.value.baseURL
    const prevRime = config.value.rimeHomeDir
    config.value = event.payload
    applyAppearance(config.value)
    if (config.value.rimeHomeDir !== prevRime) {
      await refreshFileList()
    }
    if (config.value.userInfo && (config.value.userInfo.uid !== prevUid || config.value.baseURL !== prevBase)) {
      getOnlineCategories()
    }
    ensureAutoSyncSchedule()
  })

  unlistenFocus = await listen('window-focused', () => {
    domInputWord.value?.focus()
  })
})

onBeforeUnmount(() => {
  window.removeEventListener('resize', onResize)
  window.removeEventListener('keydown', onKeydown)
  if (mediaQuery && onMediaChange) mediaQuery.removeEventListener('change', onMediaChange)
  if (autoSyncInterval) clearInterval(autoSyncInterval)
  if (autoSyncDebounce) clearTimeout(autoSyncDebounce)
  if (codeDebounceTimer) clearTimeout(codeDebounceTimer)
  if (dictLoadingTimer) clearTimeout(dictLoadingTimer)
  unlistenConfig?.()
  unlistenFocus?.()
})
</script>
