<template>
  <!-- 邮箱二次确认弹窗 -->
    <div class="modal confirm-modal" v-if="emailConfirm">
      <div class="modal-panel">
        <div class="modal-close" @click="emailConfirm = null">
          <img src="/assets/img/delete_white.svg" alt="close" />
        </div>
        <div class="modal-header">
          <div class="id">{{ emailConfirm.title }}</div>
        </div>
        <div class="modal-body">
          <p class="confirm-desc">{{ emailConfirm.message }}</p>
          <div class="input-item">
            <label for="confirm-email-input">请输入账号邮箱 {{ emailConfirm.expected }}</label>
            <input id="confirm-email-input" type="text" v-model="emailConfirm.typed" @keydown.enter="submitEmailConfirm" />
          </div>
        </div>
        <div class="modal-footer">
          <div class="btn btn-primary" @click="emailConfirm = null">取消</div>
          <div class="btn btn-red ml-2" @click="submitEmailConfirm">确认执行</div>
        </div>
      </div>
    </div>

    <nav class="config-category-nav radio-list">
      <div
        v-for="category in categories"
        :key="category.id"
        :class="['radio-list-item', { active: activeCategory === category.id }]"
        @click="activeCategory = category.id"
      >{{ category.label }}</div>
    </nav>

    <div class="config-category-body">
      <!-- 码表 -->
      <template v-if="activeCategory === 'dict'">
        <section v-if="config.fileNameList">
          <div class="section-title">
            <h3>初始文件</h3>
            <div class="desc">程序打开时，自动载入的码表文件</div>
          </div>
          <div class="section-content">
            <div class="config-file-list">
              <div
                v-for="file in config.fileNameList"
                :key="file.path"
                :class="['config-file-list-item', { active: file.path === config.initFileName }]"
                @click="config.initFileName = file.path"
              >
                <div class="name">{{ file.name }}</div>
                <div class="path">{{ file.path }}</div>
              </div>
            </div>
          </div>
        </section>

        <section v-if="config.fileNameList">
          <div class="section-title">
            <h3>命名码表文件</h3>
            <div class="desc">个性化配置文件名称，修改后会同步到主窗口</div>
          </div>
          <div class="section-content">
            <div class="rename-file-list">
              <div class="rename-file-list-item" v-for="file in config.fileNameList" :key="'r-' + file.path">
                <input v-model="file.name" />
                <div class="filepath">{{ file.path }}</div>
              </div>
            </div>
          </div>
        </section>

        <section v-if="config.fileNameList">
          <div class="section-title">
            <h3>主码表文件</h3>
            <div class="desc">自定义指定你的主码表文件，在搜索词条展示已存在词条时有用。</div>
          </div>
          <div class="section-content">
            <div class="config-file-list">
              <div
                v-for="file in config.fileNameList"
                :key="'m-' + file.path"
                :class="['config-file-list-item', { active: file.path === config.mainDictFileName }]"
                @click="config.mainDictFileName = file.path"
              >
                <div class="name">{{ file.name }}</div>
                <div class="path">{{ file.path }}</div>
              </div>
            </div>
          </div>
        </section>

        <section v-if="config.fileNameList">
          <div class="section-title">
            <h3>拼音词库</h3>
            <div class="desc">选中词条「添加到拼音词库」时写入的目标文件，按拼音词库原有编码顺序插入。</div>
          </div>
          <div class="section-content">
            <div class="config-file-list">
              <div
                v-for="file in config.fileNameList"
                :key="'p-' + file.path"
                :class="['config-file-list-item', { active: file.path === config.pinyinDictFileName }]"
                @click="config.pinyinDictFileName = file.path"
              >
                <div class="name">{{ file.name }}</div>
                <div class="path">{{ file.path }}</div>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>参考码表</h3>
            <div class="desc">添加新词时、批量生成编码时使用的码表，格式：前词后码，tab 分隔。</div>
            <div class="desc">正常的 Rime 码表文件都能正常使用，程序会自动只选取单字部分使用。</div>
            <div class="desc">默认情况下使用 wubi86_jidian.dict.yaml 作为参考码表。</div>
          </div>
          <div class="section-content">
            <div class="check-item">
              <p>{{ config.hasSetDictMap ? '已添加码表文件' : '请选择码表文件' }}</p>
              <div class="btn btn-primary" @click="chooseDictMap">选择文件</div>
            </div>
          </div>
        </section>
      </template>

      <!-- 输入法 -->
      <template v-if="activeCategory === 'ime'">
        <section>
          <div class="section-title">
            <h3>自动部署</h3>
            <div class="desc">加词、删词、编辑后是否自动保存并部署；保存按钮是否顺带部署</div>
          </div>
          <div class="section-content">
            <div class="check-item">
              <div class="label">加词后，自动保存并部署输入法</div>
              <div class="audio-switch">
                <input v-model="config.autoDeployOnAdd" type="checkbox" id="autoDeployAdd" />
                <label for="autoDeployAdd"></label>
              </div>
            </div>
            <div class="check-item">
              <div class="label">删词后，自动保存并部署输入法</div>
              <div class="audio-switch">
                <input v-model="config.autoDeployOnDelete" type="checkbox" id="autoDeployDelete" />
                <label for="autoDeployDelete"></label>
              </div>
            </div>
            <div class="check-item">
              <div class="label">编辑词后，自动保存并部署输入法</div>
              <div class="audio-switch">
                <input v-model="config.autoDeployOnEdit" type="checkbox" id="autoDeployEdit" />
                <label for="autoDeployEdit"></label>
              </div>
            </div>
            <div class="check-item">
              <div class="label">保存后，自动部署输入法</div>
              <div class="audio-switch">
                <input v-model="config.autoDeployOnSave" type="checkbox" id="autoDeploySave" />
                <label for="autoDeploySave"></label>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>输入法配置目录</h3>
            <div class="desc">工具自动读取的输入法配置文件目录。下面两个按钮按当前系统填入对应目录。</div>
          </div>
          <div class="section-content">
            <div class="check-item">
              <p>{{ config.rimeHomeDir || '默认目录' }}</p>
              <div class="btn btn-primary" @click="chooseRimeHomeDir">选择目录</div>
              <div :class="['btn', isShortcutHome('rime') ? 'btn-green' : 'btn-blue']" :title="shortcutHomes.rime" @click="useShortcutHome('rime')">切到 Rime 目录</div>
              <div :class="['btn', isShortcutHome('meifeng') ? 'btn-green' : 'btn-blue']" :title="shortcutHomes.meifeng" @click="useShortcutHome('meifeng')">切到玫枫目录</div>
              <div v-if="config.rimeHomeDir" class="btn btn-orange" @click="config.rimeHomeDir = ''">清除设置</div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>输入法程序目录</h3>
            <div class="desc">适用于 Windows。程序安装位置，用于自动部署。未手动指定时会自动查找最新版本的 weasel 目录。</div>
          </div>
          <div class="section-content">
            <div class="check-item">
              <p>{{ config.rimeExecDir || '未手动指定' }}</p>
              <p v-if="!config.rimeExecDir && resolvedRimeExecDir">自动检测：{{ resolvedRimeExecDir }}</p>
              <p v-if="!config.rimeExecDir && !resolvedRimeExecDir">自动检测：未找到 WeaselDeployer.exe</p>
              <div class="btn btn-primary" @click="chooseRimeExecDir">选择目录</div>
              <div v-if="config.rimeExecDir" class="btn btn-orange" @click="clearRimeExecDir">清除设置</div>
            </div>
          </div>
        </section>
      </template>

      <!-- 操作 -->
      <template v-if="activeCategory === 'behavior'">
        <section>
          <div class="section-title">
            <h3>回车动作</h3>
            <div class="desc">定义搜索框中按回车键的动作</div>
          </div>
          <div class="section-content">
            <div class="check-list">
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="add" v-model="config.enterKeyBehavior" name="enterKey" id="radioAddNew" type="radio" />
                  <label class="radio" for="radioAddNew"></label>
                </div>
                <div class="label">添加新词</div>
              </div>
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="search" v-model="config.enterKeyBehavior" name="enterKey" id="radioSearch" type="radio" />
                  <label class="radio" for="radioSearch"></label>
                </div>
                <div class="label">搜索</div>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>搜索</h3>
            <div class="desc">搜索匹配的内容</div>
          </div>
          <div class="section-content">
            <div class="check-list">
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="code" v-model="config.searchMethod" name="searchMethod" id="radioSearchCode" type="radio" />
                  <label class="radio" for="radioSearchCode"></label>
                </div>
                <div class="label">编码</div>
              </div>
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="phrase" v-model="config.searchMethod" name="searchMethod" id="radioSearchPhrase" type="radio" />
                  <label class="radio" for="radioSearchPhrase"></label>
                </div>
                <div class="label">词条</div>
              </div>
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="both" v-model="config.searchMethod" name="searchMethod" id="radioSearchBoth" type="radio" />
                  <label class="radio" for="radioSearchBoth"></label>
                </div>
                <div class="label">编码 和 词条</div>
              </div>
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="any" v-model="config.searchMethod" name="searchMethod" id="radioSearchAny" type="radio" />
                  <label class="radio" for="radioSearchAny"></label>
                </div>
                <div class="label">编码 或 词条</div>
              </div>
            </div>
          </div>
        </section>
      </template>

      <!-- 外观 -->
      <template v-if="activeCategory === 'appearance'">
        <section>
          <div class="section-title">
            <h3>主题</h3>
            <div class="desc">切换主题</div>
          </div>
          <div class="section-content">
            <div class="check-list">
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="black" v-model="config.theme" name="theme" id="themeBlack" type="radio" />
                  <label class="radio" for="themeBlack"></label>
                </div>
                <div class="label">暗黑</div>
              </div>
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="white" v-model="config.theme" name="theme" id="themeWhite" type="radio" />
                  <label class="radio" for="themeWhite"></label>
                </div>
                <div class="label">明亮</div>
              </div>
              <div class="check-item">
                <div class="checkbox-cell">
                  <input value="auto" v-model="config.theme" name="theme" id="themeAuto" type="radio" />
                  <label class="radio" for="themeAuto"></label>
                </div>
                <div class="label">跟随系统</div>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>字体大小</h3>
            <div class="desc">调整界面整体字号，其它文字大小会随之联动</div>
          </div>
          <div class="section-content">
            <div class="check-list">
              <div class="check-item" v-for="size in fontSizeOptions" :key="size">
                <div class="checkbox-cell">
                  <input :value="size" v-model.number="config.fontSize" name="fontSize" :id="'fontSize' + size" type="radio" />
                  <label class="radio" :for="'fontSize' + size"></label>
                </div>
                <div class="label">{{ size }}px</div>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>词条快捷操作</h3>
            <div class="desc">点击卡片切换词条行右侧快捷操作按钮的显示状态，全部关闭后不占用列宽</div>
          </div>
          <div class="section-content">
            <div class="word-op-grid">
              <label
                v-for="item in wordOpItems"
                :key="item.key"
                :class="['word-op-card', { active: config.wordOperations[item.key] }]"
              >
                <input type="checkbox" v-model="config.wordOperations[item.key]" />
                <span class="word-op-icons">
                  <img v-for="(src, idx) in item.icons" :key="idx" :src="src" :alt="item.label" />
                </span>
                <span class="word-op-label">{{ item.label }}</span>
              </label>
            </div>
          </div>
        </section>
      </template>

      <!-- 同步 -->
      <template v-if="activeCategory === 'sync'">
        <section>
          <div class="section-title">
            <h3>请求地址</h3>
            <div class="desc">数据交互的线上地址</div>
          </div>
          <div class="section-content">
            <div class="login-panel">
              <div class="input-item">
                <label for="baseURL">请求地址</label>
                <input style="width: 300px" id="baseURL" type="text" v-model.lazy="config.baseURL" />
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>账号登录</h3>
            <div class="desc">
              <p>同步个人词库需先登录 portal 账号（与 Mac / Windows / iOS 输入法共用）。</p>
              <template v-if="!(config.userInfo && config.userInfo.uid)">
                <p>
                  尚无账号：请先 <a href="#" @click.prevent="openExternal(applyHref)">提交注册申请</a>，
                  审核通过后会邮件附邀请码，再在 <a href="#" @click.prevent="openExternal(regHref)">注册页</a> 完成注册与邮箱验证。
                </p>
                <p class="sync-register-fee-note">{{ PAID_NOTE }}</p>
              </template>
            </div>
          </div>
          <div class="section-content">
            <div class="login-panel">
              <div class="input-item">
                <label for="email">Email</label>
                <input id="email" type="text" v-model="loginForm.email" />
              </div>
              <div class="input-item ml-3">
                <label for="password">密码</label>
                <input id="password" type="password" v-model="loginForm.password" />
              </div>
              <div class="login-long-lived ml-3">
                <div class="audio-switch">
                  <input id="longLived" type="checkbox" v-model="loginForm.longLived" />
                  <label for="longLived"></label>
                </div>
                <label for="longLived">长期登录（改密前不过期）</label>
              </div>
              <div class="btn btn-primary ml-3" @click="login">登录</div>
              <div class="btn btn-orange ml-1" v-if="config.userInfo && config.userInfo.uid" @click="logout">退出登录</div>
              <div class="login-tip">{{ loginTip }}</div>
            </div>
            <div class="login-user-info" v-if="config.userInfo && config.userInfo.uid">
              <div class="login-user-info-item"><div class="label">uid: </div><div class="uid">{{ config.userInfo.uid }}</div></div>
              <div class="login-user-info-item"><div class="label">nickname: </div><div class="nickname">{{ config.userInfo.nickname }}</div></div>
              <div class="login-user-info-item"><div class="label">email: </div><div class="email">{{ config.userInfo.email }}</div></div>
              <div class="login-user-info-item"><div class="label">token: </div><div class="token" :title="config.userInfo.token">{{ config.userInfo.token }}</div></div>
            </div>
          </div>
        </section>

        <section v-if="config.userInfo && config.userInfo.uid">
          <div class="section-title">
            <h3>登录设备</h3>
            <div class="desc">当前账号已登录的设备。退出后，该设备需要重新登录。</div>
          </div>
          <div class="section-content">
            <div v-if="sessionsLoading && !sessions.length" class="session-empty">正在加载…</div>
            <div v-else-if="!sessions.length" class="session-empty">暂无登录设备</div>
            <div v-else class="session-list">
              <div class="session-card" v-for="item in sessions" :key="item.id">
                <div class="session-card-head">
                  <div class="session-name" :title="sessionDeviceTitle(item)">{{ sessionDeviceTitle(item) }}</div>
                  <div class="session-badges">
                    <span class="session-badge" v-if="isCurrentSession(item)">本机</span>
                    <span class="session-badge session-badge-muted" v-if="item.long_lived">长期</span>
                  </div>
                </div>
                <div class="session-meta" v-if="sessionPlatformLine(item)">{{ sessionPlatformLine(item) }}</div>
                <div class="session-meta" v-if="item.created_at">登录 {{ item.created_at }}</div>
                <div class="session-meta" v-if="item.last_used_at">最近 {{ item.last_used_at }}</div>
                <div class="session-meta" v-if="!item.long_lived && item.expires_at">到期 {{ item.expires_at }}</div>
                <div class="session-action">
                  <div
                    class="btn btn-orange"
                    :class="{ disabled: revokingSessionId === item.id }"
                    @click="revokeSession(item)"
                  >{{ isCurrentSession(item) ? '退出本机' : '退出此设备' }}</div>
                </div>
              </div>
            </div>
          </div>
        </section>

        <section v-if="config.userInfo && config.userInfo.uid">
          <div class="section-title">
            <h3>账号数据</h3>
            <div class="desc">
              <p><strong>删除线上同步数据</strong>：清空云端备份的个人词库，同步次数归零。本机词库、账号资料和已提交词条不受影响。</p>
              <p><strong>注销账号</strong>：永久删除账号及全部线上数据，无法恢复；本机词库仍保留在本地。</p>
              <p>两项操作都需要完整输入账号邮箱后才能执行。</p>
            </div>
          </div>
          <div class="section-content">
            <div class="check-item">
              <div class="btn btn-orange" @click="requestClearSyncData">删除线上同步数据</div>
              <div class="btn btn-red ml-1" @click="requestDestroyAccount">注销账号</div>
            </div>
          </div>
        </section>
      </template>

      <!-- 关于 -->
      <template v-if="activeCategory === 'about'">
        <section>
          <div class="about-hero">
            <img class="about-icon" src="/assets/img/appIcon/appIcon.png" alt="五笔码表助手" />
            <div class="about-hero-text">
              <h2>五笔码表助手</h2>
              <div class="about-version">
                版本 v{{ appVersion }}<span v-if="tauriVersion"> · Tauri {{ tauriVersion }}</span> · Rust + Vue 3
              </div>
              <div class="about-desc">用于管理 Rime 五笔词库的跨平台桌面工具，主要服务于 rime-wubi86-jidian 方案。</div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>基本信息</h3>
          </div>
          <div class="section-content">
            <div class="about-list">
              <div class="about-row">
                <span class="about-key">作者</span>
                <span class="about-val">KyleBing（<a href="#" @click.prevent="openExternal('mailto:kylebing@163.com')">kylebing@163.com</a>）</span>
              </div>
              <div class="about-row">
                <span class="about-key">应用标识</span>
                <span class="about-val about-mono">cn.kylebing.wubi-dict-editor</span>
              </div>
              <div class="about-row">
                <span class="about-key">开源协议</span>
                <span class="about-val"><a href="#" @click.prevent="openExternal('https://www.gnu.org/licenses/gpl-3.0.html')">GNU GPL v3.0</a></span>
              </div>
              <div class="about-row">
                <span class="about-key">交流群（QQ）</span>
                <span class="about-val about-mono">1064664481</span>
              </div>
              <div class="about-row">
                <span class="about-key">配置目录</span>
                <span class="about-val">
                  <span class="about-mono">~/wubi-dict-editor/</span>
                  <span class="btn btn-primary btn-sm ml-2" @click="openConfigFolder">打开目录</span>
                </span>
              </div>
            </div>
          </div>
        </section>

        <section>
          <div class="section-title">
            <h3>相关链接</h3>
          </div>
          <div class="section-content">
            <div class="about-list">
              <div class="about-row" v-for="link in aboutLinks" :key="link.url">
                <span class="about-key">{{ link.label }}</span>
                <span class="about-val">
                  <a href="#" @click.prevent="openExternal(link.url)">{{ link.url }}</a>
                </span>
              </div>
            </div>
          </div>
        </section>
      </template>

      <!-- 更新 -->
      <template v-if="activeCategory === 'update'">
        <section>
          <div class="about-hero">
            <img class="about-icon" src="/assets/img/appIcon/appIcon.png" alt="五笔码表助手" />
            <div class="about-hero-text">
              <h2>检查更新</h2>
              <div class="about-version">
                当前版本 v{{ appVersion }}<span v-if="tauriVersion"> · Tauri {{ tauriVersion }}</span>
              </div>
              <div class="about-desc">从 GitHub Release 比对最新正式版，需手动检查与下载。</div>
            </div>
          </div>
        </section>
        <section>
          <div class="section-title">
            <h3>版本信息</h3>
          </div>
          <div class="section-content">
            <div class="about-update">
              <div class="about-update-actions">
                <div
                  :class="['btn btn-primary btn-sm', { disabled: updateChecking }]"
                  @click="!updateChecking && checkAppUpdate()"
                >{{ updateChecking ? '检查中…' : '检查更新' }}</div>
                <a
                  href="#"
                  class="about-update-link"
                  @click.prevent="openExternal('https://github.com/KyleBing/wubi-dict-editor-tauri/releases')"
                >GitHub Releases</a>
              </div>
              <div v-if="updateMessage" :class="['about-update-msg', updateMsgTone]">{{ updateMessage }}</div>
              <template v-if="updateResult">
                <div class="about-list mt-1">
                  <div class="about-row">
                    <span class="about-key">当前版本</span>
                    <span class="about-val about-mono">v{{ updateResult.currentVersion }}</span>
                  </div>
                  <div class="about-row">
                    <span class="about-key">最新版本</span>
                    <span class="about-val about-mono">v{{ updateResult.latestVersion }}</span>
                  </div>
                  <div class="about-row" v-if="updateResult.publishedAt">
                    <span class="about-key">发布时间</span>
                    <span class="about-val">{{ formatReleaseTime(updateResult.publishedAt) }}</span>
                  </div>
                </div>
                <div v-if="updateResult.hasUpdate" class="about-update-actions mt-1">
                  <div
                    class="btn btn-blue btn-sm"
                    @click="openExternal(updateResult.releaseUrl)"
                  >打开发布页</div>
                  <div
                    v-if="updateResult.downloadUrl"
                    class="btn btn-green btn-sm"
                    :title="updateResult.downloadName || ''"
                    @click="openExternal(updateResult.downloadUrl)"
                  >下载安装包</div>
                </div>
                <pre
                  v-if="updateResult.hasUpdate && updateResult.notes"
                  class="about-update-notes"
                >{{ updateResult.notes }}</pre>
              </template>
              <div class="about-update-hint">不会自动弹窗提醒。发版依赖 GitHub Actions（推送 <span class="about-mono">v*</span> 标签）。</div>
            </div>
          </div>
        </section>
      </template>

      <div class="login-tip mt-2" v-if="loginTip && activeCategory !== 'sync'">{{ loginTip }}</div>
    </div>
</template>

<script setup>
import { ref, reactive, computed, watch, onMounted, onBeforeUnmount, nextTick } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getTauriVersion, getVersion } from '@tauri-apps/api/app'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { openUrl } from '@tauri-apps/plugin-opener'
import { applyAppearance, normalizeFontSize, systemPrefersDark } from '../../utils/appearance'
import { parseErrorMessage } from '../../utils/helpers'
import { DEFAULT_CONFIG, DEFAULT_WORD_OPERATIONS, PAID_NOTE, migrateBaseURL, registerApplyHref, registerHref } from '../../utils/constants'

const categories = [
  { id: 'dict', label: '码表' },
  { id: 'ime', label: '输入法' },
  { id: 'behavior', label: '操作' },
  { id: 'appearance', label: '外观' },
  { id: 'sync', label: '同步' },
  { id: 'update', label: '更新' },
  { id: 'about', label: '关于' },
]
const aboutLinks = [
  { label: 'GitHub 仓库', url: 'https://github.com/KyleBing/wubi-dict-editor-tauri' },
  { label: '问题反馈', url: 'https://github.com/KyleBing/wubi-dict-editor-tauri/issues' },
  { label: '五笔方案仓库', url: 'https://github.com/KyleBing/rime-wubi86-jidian' },
  { label: '旧版 Electron 仓库', url: 'https://github.com/KyleBing/wubi-dict-editor' },
  { label: '说明站', url: 'https://kylebing.cn/wubi/' },
  { label: '在线管理后台', url: 'https://kylebing.cn/wubi/manager/' },
]
const fontSizeOptions = [12, 13, 14, 15, 16]

function resolveCategory(tab) {
  return categories.some(c => c.id === tab) ? tab : 'dict'
}

const config = ref(JSON.parse(JSON.stringify(DEFAULT_CONFIG)))
const configLoaded = ref(false)
const activeCategory = ref(resolveCategory(new URLSearchParams(window.location.search).get('tab')))
const appVersion = ref('2.0.2')
const tauriVersion = ref('')
const updateChecking = ref(false)
const updateResult = ref(null)
const updateMessage = ref('')
const updateMsgTone = ref('') // '' | 'ok' | 'warn' | 'err'
const isSysDark = ref(systemPrefersDark())

function formatReleaseTime(iso) {
  if (!iso) return ''
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  const pad = n => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}

async function checkAppUpdate() {
  updateChecking.value = true
  updateMessage.value = ''
  updateMsgTone.value = ''
  updateResult.value = null
  try {
    const res = await invoke('check_app_update')
    updateResult.value = res
    if (res.hasUpdate) {
      updateMessage.value = `发现新版本 v${res.latestVersion}，可前往 GitHub 手动下载安装。`
      updateMsgTone.value = 'warn'
    } else {
      updateMessage.value = `已是最新版本 v${res.latestVersion}`
      updateMsgTone.value = 'ok'
    }
  } catch (err) {
    updateMessage.value = parseErrorMessage(err, '检查更新失败')
    updateMsgTone.value = 'err'
  } finally {
    updateChecking.value = false
  }
}
const isDarkTheme = computed(() => {
  if (config.value.theme === 'black') return true
  if (config.value.theme === 'white') return false
  return isSysDark.value
})
const wordOpItems = computed(() => {
  const dark = isDarkTheme.value
  return [
    {
      key: 'moveUpDown',
      label: '上移 / 下移',
      icons: [dark ? '/assets/img/up_white.svg' : '/assets/img/up.svg', dark ? '/assets/img/down_white.svg' : '/assets/img/down.svg'],
    },
    {
      key: 'swapPriority',
      label: '调换权重',
      icons: [dark ? '/assets/img/up_white.svg' : '/assets/img/up_alt.svg', dark ? '/assets/img/down_white.svg' : '/assets/img/down_alt.svg'],
    },
    {
      key: 'edit',
      label: '编辑',
      icons: [dark ? '/assets/img/edit_white.svg' : '/assets/img/edit.svg'],
    },
    {
      key: 'delete',
      label: '删除',
      icons: [dark ? '/assets/img/delete_white.svg' : '/assets/img/delete.svg'],
    },
  ]
})
const shortcutHomes = ref({ rime: '', meifeng: '', platform: 'darwin' })
const resolvedRimeExecDir = ref('')

const loginForm = reactive({ email: '', password: '', longLived: true })
const sessions = ref([])
const sessionsLoading = ref(false)
const revokingSessionId = ref(null)
const loginTip = ref('')
const emailConfirm = ref(null)
let tipTimer = null
let unlistenConfig = null
let unlistenCategory = null
let mediaQuery = null
let onMediaChange = null
let ignoreNextSave = false

const applyHref = computed(() => registerApplyHref(config.value.baseURL))
const regHref = computed(() => registerHref(config.value.baseURL))

function showTip(message, duration = 3000) {
  if (!message) return
  if (tipTimer) clearTimeout(tipTimer)
  loginTip.value = String(message)
  tipTimer = setTimeout(() => {
    loginTip.value = ''
    tipTimer = null
  }, duration)
}

function openExternal(url) {
  openUrl(url).catch(() => {})
}

function openConfigFolder() {
  invoke('open_folder', { kind: 'config' }).catch((err) => {
    showTip(parseErrorMessage(err, '打开目录失败'))
  })
}

function normalizePath(p) {
  return String(p || '').replace(/[\\/]+/g, '/').replace(/\/$/, '')
}

function isShortcutHome(kind) {
  const current = config.value.rimeHomeDir
  if (!current) return false
  const target = kind === 'meifeng' ? shortcutHomes.value.meifeng : shortcutHomes.value.rime
  if (shortcutHomes.value.platform === 'win32') {
    return normalizePath(current).toLowerCase() === normalizePath(target).toLowerCase()
  }
  return normalizePath(current) === normalizePath(target)
}

function useShortcutHome(kind) {
  config.value.rimeHomeDir = kind === 'meifeng' ? shortcutHomes.value.meifeng : shortcutHomes.value.rime
}

async function mergeFileList() {
  const fileList = await invoke('get_file_list')
  fileList.sort((a, b) => (a.name > b.name ? 1 : -1))
  if (config.value.fileNameList && config.value.fileNameList.length > 0) {
    const map = new Map()
    for (const item of config.value.fileNameList) {
      if (fileList.some(f => f.path === item.path)) {
        map.set(item.path, item)
      }
    }
    for (const f of fileList) {
      if (!map.has(f.path)) map.set(f.path, f)
    }
    config.value.fileNameList = [...map.values()]
  } else {
    config.value.fileNameList = fileList
  }
}

async function refreshResolvedRimeExecDir() {
  const info = await invoke('resolve_rime_exec_dir')
  resolvedRimeExecDir.value = info.resolved || ''
}

async function chooseRimeHomeDir() {
  const dir = await openDialog({ directory: true, multiple: false, defaultPath: config.value.rimeHomeDir || shortcutHomes.value.rime })
  if (dir) config.value.rimeHomeDir = dir
}

async function chooseRimeExecDir() {
  const dir = await openDialog({ directory: true, multiple: false, defaultPath: config.value.rimeExecDir || resolvedRimeExecDir.value || undefined })
  if (!dir) return
  try {
    config.value.rimeExecDir = await invoke('validate_rime_exec_dir', { dir })
    refreshResolvedRimeExecDir()
  } catch (err) {
    showTip(parseErrorMessage(err))
  }
}

function clearRimeExecDir() {
  config.value.rimeExecDir = ''
  refreshResolvedRimeExecDir()
}

async function chooseDictMap() {
  const filePath = await openDialog({
    multiple: false,
    defaultPath: config.value.rimeHomeDir || shortcutHomes.value.rime,
    filters: [{ name: '码表文件', extensions: ['text', 'txt', 'yaml', 'yml'] }],
  })
  if (!filePath) return
  try {
    const count = await invoke('import_dict_map_file', { filePath })
    config.value.hasSetDictMap = true
    showTip(`参考码表已导入，共 ${count} 条单字编码`)
  } catch (err) {
    showTip(parseErrorMessage(err, '导入失败'), 4000)
  }
}

async function login() {
  if (!loginForm.email || !loginForm.password) {
    showTip('请填写邮箱和密码')
    return
  }
  if (!config.value.baseURL) {
    showTip('请先填写请求地址')
    return
  }
  const res = await invoke('api_login', {
    email: loginForm.email,
    password: loginForm.password,
    longLived: loginForm.longLived,
  })
  if (res.success) {
    showTip('登录成功')
    config.value.userInfo = res.data
    loginForm.password = ''
    if (res.data && typeof res.data.long_lived === 'boolean') {
      loginForm.longLived = res.data.long_lived
    }
    loadSessions()
  } else {
    showTip(res.message || '登录失败', 4000)
  }
}

function clearLocalLogin() {
  sessions.value = []
  revokingSessionId.value = null
  config.value.userInfo = null
  loginForm.email = ''
  loginForm.password = ''
  loginForm.longLived = true
}

function logout() {
  clearLocalLogin()
  showTip('已退出登录')
}

function isCurrentSession(item) {
  if (!item) return false
  if (item.current) return true
  const sid = config.value.userInfo?.session_id
  return sid != null && item.id != null && String(item.id) === String(sid)
}

function sessionClientLabel(client) {
  const map = {
    'wubi86-ios': 'iOS 输入法',
    'wubi86-macos': 'macOS 输入法',
    'wubi86-windows': 'Windows 输入法',
    'wubi86-android': 'Android 输入法',
    'wubi-dict-editor': '码表助手',
    'ios-wubi-manager': '注册管理',
  }
  const key = String(client || '').trim()
  return map[key] || key
}

function sessionDeviceTitle(item) {
  const name = String(item?.device_name || '').trim()
  return name || sessionClientLabel(item?.client) || '未知设备'
}

function sessionPlatformLine(item) {
  const parts = []
  const client = sessionClientLabel(item?.client)
  const title = sessionDeviceTitle(item)
  if (client && client !== title) parts.push(client)
  const ip = String(item?.ip || '').trim()
  if (ip) parts.push(ip)
  return parts.join(' · ')
}

async function loadSessions() {
  const u = config.value.userInfo
  if (!u || !u.uid || !u.token) {
    sessions.value = []
    return
  }
  sessionsLoading.value = true
  try {
    const res = await invoke('api_request', { method: 'GET', path: 'user/sessions' })
    sessions.value = Array.isArray(res.data?.list) ? res.data.list : []
  } catch (err) {
    showTip(parseErrorMessage(err, '获取登录设备失败'))
  } finally {
    sessionsLoading.value = false
  }
}

async function revokeSession(item) {
  if (!item?.id || revokingSessionId.value) return
  revokingSessionId.value = item.id
  const isCurrent = isCurrentSession(item)
  try {
    const res = await invoke('api_request', {
      method: 'DELETE',
      path: 'user/sessions',
      body: { id: item.id },
    })
    showTip(res.message || '已退出此设备')
    if (isCurrent) clearLocalLogin()
    else loadSessions()
  } catch (err) {
    showTip(parseErrorMessage(err, '退出失败'))
  } finally {
    if (revokingSessionId.value === item.id) revokingSessionId.value = null
  }
}

function requestClearSyncData() {
  const expected = String(config.value.userInfo?.email || '').trim()
  if (!expected) {
    showTip('没有读到账号邮箱，请重新登录后再试')
    return
  }
  emailConfirm.value = {
    action: 'clear',
    title: '删除线上同步数据',
    message: '云端备份的个人词库会被删除，同步次数归零。本机词库和账号资料不受影响，下次自动同步时会重新上传本机词库。',
    expected,
    typed: '',
  }
}

function requestDestroyAccount() {
  const expected = String(config.value.userInfo?.email || '').trim()
  if (!expected) {
    showTip('没有读到账号邮箱，请重新登录后再试')
    return
  }
  emailConfirm.value = {
    action: 'destroy',
    title: '注销账号',
    message: '注销会永久删除账号资料、云端个人词库、本人提交的词条、邀请码、邮箱验证记录和本人提交的注册申请。注销后无法登录，也无法恢复；本机词库仍保留在本地。',
    expected,
    typed: '',
  }
}

async function submitEmailConfirm() {
  const ctx = emailConfirm.value
  if (!ctx) return
  if (ctx.typed.trim().toLowerCase() !== ctx.expected.toLowerCase()) {
    showTip('邮箱不一致，操作已取消')
    emailConfirm.value = null
    return
  }
  emailConfirm.value = null
  try {
    if (ctx.action === 'clear') {
      const res = await invoke('api_request', { method: 'DELETE', path: 'user/clear-sync-data' })
      showTip(res.message || '线上同步数据已删除')
    } else {
      const res = await invoke('api_request', { method: 'DELETE', path: 'user/destroy-account' })
      clearLocalLogin()
      showTip(res.message || '账号已注销')
    }
  } catch (err) {
    showTip(parseErrorMessage(err, '操作失败'), 4000)
  }
}

watch(
  config,
  async (val) => {
    applyAppearance(val)
    if (!configLoaded.value) return
    if (ignoreNextSave) {
      ignoreNextSave = false
      return
    }
    try {
      await invoke('save_config', { config: val })
    } catch (err) {
      showTip(parseErrorMessage(err, '保存配置失败'))
    }
  },
  { deep: true }
)

watch(activeCategory, (tab, prev) => {
  if (tab === 'update' && tab !== prev && !updateChecking.value) {
    checkAppUpdate()
  }
}, { immediate: true })

onMounted(async () => {
  if (window.matchMedia) {
    mediaQuery = window.matchMedia('(prefers-color-scheme: dark)')
    onMediaChange = (e) => { isSysDark.value = e.matches }
    isSysDark.value = mediaQuery.matches
    mediaQuery.addEventListener('change', onMediaChange)
  }
  getVersion().then(v => { if (v) appVersion.value = v }).catch(() => {})
  getTauriVersion().then(v => { if (v) tauriVersion.value = v }).catch(() => {})
  shortcutHomes.value = await invoke('get_shortcut_homes_cmd')
  const loaded = await invoke('get_config')
  loaded.baseURL = migrateBaseURL(loaded.baseURL)
  loaded.fontSize = normalizeFontSize(loaded.fontSize)
  config.value = {
    ...JSON.parse(JSON.stringify(DEFAULT_CONFIG)),
    ...loaded,
    wordOperations: { ...DEFAULT_WORD_OPERATIONS, ...(loaded.wordOperations || {}) },
  }
  applyAppearance(config.value)
  if (config.value.userInfo) {
    loginForm.email = config.value.userInfo.email || ''
    if (typeof config.value.userInfo.long_lived === 'boolean') {
      loginForm.longLived = config.value.userInfo.long_lived
    }
  }
  await mergeFileList()
  if (shortcutHomes.value.platform === 'win32') {
    refreshResolvedRimeExecDir()
  }
  await loadSessions()
  await nextTick()
  configLoaded.value = true

  unlistenConfig = await listen('config-updated', (e) => {
    ignoreNextSave = true
    config.value = {
      ...JSON.parse(JSON.stringify(DEFAULT_CONFIG)),
      ...e.payload,
      wordOperations: { ...DEFAULT_WORD_OPERATIONS, ...(e.payload?.wordOperations || {}) },
    }
    applyAppearance(config.value)
  })
  unlistenCategory = await listen('config-set-category', (e) => {
    activeCategory.value = resolveCategory(e.payload)
  })
})

onBeforeUnmount(() => {
  if (tipTimer) clearTimeout(tipTimer)
  if (mediaQuery && onMediaChange) mediaQuery.removeEventListener('change', onMediaChange)
  unlistenConfig?.()
  unlistenCategory?.()
})
</script>
