import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const __dirname = path.dirname(fileURLToPath(import.meta.url))
const rootDir = path.resolve(__dirname, '..')

const args = process.argv.slice(2)
const checkFlag = args.includes('--check')
const positional = args.filter(a => a !== '--check')
const tag = (positional[0] || '').trim()
const outPath = positional[1] || ''
const version = tag.replace(/^v/i, '')

const macosSigned = process.env.MACOS_SIGNED === 'true'
const macosNotarized = process.env.MACOS_NOTARIZED === 'true'

function extractChangelogSection(changelog, versionTag) {
  if (!changelog || !versionTag) return ''
  const normalized = versionTag.replace(/^v/i, '')
  const escaped = normalized.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const headingRe = new RegExp(`^##\\s+v?${escaped}(?:\\s|\\(|—|–|$)`, 'i')
  const lines = changelog.replace(/\r\n/g, '\n').split('\n')
  let start = -1
  let end = lines.length
  for (let i = 0; i < lines.length; i++) {
    if (start === -1) {
      if (headingRe.test(lines[i])) {
        start = i + 1
      }
    } else if (/^##\s+/.test(lines[i])) {
      end = i
      break
    }
  }
  if (start === -1) return ''
  return lines.slice(start, end).join('\n').trim()
}

function buildDownloadFooter(ver) {
  const v = ver || 'x.y.z'
  const lines = [
    '## 下载说明',
    '',
    '| 系统 | 文件 | 说明 |',
    '| --- | --- | --- |',
    `| **macOS Apple Silicon**（M1–M4） | \`WubiDictEditor-${v}-macos-arm64.dmg\` | 拖入应用程序目录打开 |`,
    `| **macOS Intel** | \`WubiDictEditor-${v}-macos-x64.dmg\` | 拖入应用程序目录打开 |`,
    `| **Windows 64 位** | \`WubiDictEditor-${v}-windows-x64-setup.exe\` / \`.msi\` | 推荐使用 NSIS 安装包 |`,
    `| **Linux 64 位** | \`WubiDictEditor-${v}-linux-x64.deb\` / \`.rpm\` / \`.AppImage\` | 按发行版选择 |`,
  ]

  if (macosNotarized) {
    lines.push('', '> macOS 安装包已完成 Apple Developer ID 签名与公证。')
  } else if (macosSigned) {
    lines.push(
      '',
      '## macOS 提示',
      '',
      '当前 macOS 安装包已完成 Developer ID 签名但尚未公证，若首次打开被 Gatekeeper 拦截，可右键 App → **打开**。',
    )
  } else {
    lines.push(
      '',
      '## macOS 无法打开时',
      '',
      '当前 macOS 安装包未配置 Apple 开发者签名。若提示「无法打开」或「已损坏」：',
      '',
      '1. 右键 App → **打开**',
      '2. 或在终端执行：',
      '',
      '```bash',
      'xattr -cr /Applications/五笔码表助手.app',
      '```',
    )
  }

  return lines.join('\n')
}

const changelogPath = path.join(rootDir, 'CHANGELOG.md')
const changelog = fs.existsSync(changelogPath) ? fs.readFileSync(changelogPath, 'utf8') : ''
const section = extractChangelogSection(changelog, tag)
const hasChangelog = Boolean(section)

const parts = []
if (section) {
  parts.push(`## 本次更新\n\n${section}`)
}
parts.push(buildDownloadFooter(version))

const output = `${parts.join('\n\n')}\n`
if (outPath) {
  fs.mkdirSync(path.dirname(path.resolve(outPath)), { recursive: true })
  fs.writeFileSync(outPath, output, 'utf8')
} else if (!checkFlag) {
  process.stdout.write(output)
}

if (checkFlag) {
  process.stdout.write(hasChangelog ? 'true' : 'false')
}
