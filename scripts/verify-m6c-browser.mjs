#!/usr/bin/env node
// M6c 浏览器验收脚本（测试先行）：
//   1. 720×480 设备模拟下所有页面无横向滚动，并归档截图到 docs/ui/
//   2. 10 万条目搜索列表虚拟滚动：Chrome rAF 帧率 + DevTools Tracing 帧数据
//   3. 键盘可达：Tab 顺序、Esc 关闭 Drawer / Dialog、焦点环可见
// 仅使用 Node 内置能力（fetch / WebSocket / child_process）驱动 Chrome DevTools Protocol，不引入新依赖。
import { spawn } from 'node:child_process'
import fs from 'node:fs'
import net from 'node:net'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const repoRoot = path.resolve(here, '..')
const desktopDir = path.join(repoRoot, 'apps/desktop')
const uiDir = path.join(repoRoot, 'docs/ui')
const tmpDir = path.join(repoRoot, '.tmp')
const viteBin = path.join(desktopDir, 'node_modules/vite/bin/vite.js')

const issues = []
const evidence = {
  generatedAt: new Date().toISOString(),
  layout: {},
  keyboard: {},
  perf: {},
  screenshots: [],
}

function fail(message) {
  issues.push(message)
  console.log('FAIL: ' + message)
}

function check(condition, message) {
  if (!condition) fail(message)
  return Boolean(condition)
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

function getFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer()
    server.on('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const address = server.address()
      const port = typeof address === 'object' && address ? address.port : 0
      server.close(() => resolve(port))
    })
  })
}

function findChrome() {
  const candidates = [
    process.env.M6C_CHROME_PATH,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  ].filter(Boolean)
  return candidates.find((candidate) => fs.existsSync(candidate)) ?? null
}

function pngSize(buffer) {
  if (buffer.length < 24 || buffer.toString('ascii', 1, 4) !== 'PNG') return null
  return { width: buffer.readUInt32BE(16), height: buffer.readUInt32BE(20) }
}

async function waitForHttp(url, timeoutMs = 30000) {
  const start = Date.now()
  let lastError = 'unknown'
  for (;;) {
    try {
      const response = await fetch(url)
      if (response.ok) return
      lastError = 'HTTP ' + response.status
    } catch (error) {
      lastError = error instanceof Error ? error.message : String(error)
    }
    if (Date.now() - start > timeoutMs) throw new Error('等待服务就绪超时: ' + url + ' (' + lastError + ')')
    await sleep(200)
  }
}

class CdpClient {
  constructor(url) {
    this.nextId = 0
    this.pending = new Map()
    this.listeners = new Map()
    this.ws = new WebSocket(url)
    this.ready = new Promise((resolve, reject) => {
      this.ws.addEventListener('open', () => resolve())
      this.ws.addEventListener('error', () => reject(new Error('CDP WebSocket 连接失败')))
    })
    this.ws.addEventListener('message', (event) => {
      const message = JSON.parse(event.data)
      if (message.id && this.pending.has(message.id)) {
        const entry = this.pending.get(message.id)
        this.pending.delete(message.id)
        if (message.error) entry.reject(new Error(message.error.message + ' (' + message.error.code + ')'))
        else entry.resolve(message.result)
        return
      }
      if (message.method) {
        for (const listener of this.listeners.get(message.method) ?? []) listener(message.params)
      }
    })
  }

  on(method, listener) {
    const list = this.listeners.get(method) ?? []
    list.push(listener)
    this.listeners.set(method, list)
  }

  async send(method, params = {}) {
    await this.ready
    const id = ++this.nextId
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject })
      this.ws.send(JSON.stringify({ id, method, params }))
    })
  }

  close() {
    try {
      this.ws.close()
    } catch {
      // ignore
    }
  }
}

const LAYOUT_PROBE = `(() => {
  const de = document.documentElement;
  const vw = window.innerWidth;
  const offenders = [];
  for (const el of document.querySelectorAll('body *')) {
    const cs = getComputedStyle(el);
    if (cs.display === 'none' || cs.visibility === 'hidden') continue;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    // 忽略 1×1 读屏器/焦点守护节点（reka-ui 的 aria-live / focus-guard / hidden input）
    if (r.width <= 2 || r.height <= 2) continue;
    if (cs.clip !== 'auto' || cs.clipPath !== 'none') continue;
    let clipped = false;
    for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
      const pcs = getComputedStyle(p);
      if (pcs.overflowX === 'hidden' || pcs.overflowX === 'auto' || pcs.overflowX === 'scroll' || pcs.overflowX === 'clip') {
        clipped = true;
        break;
      }
    }
    if (!clipped && (r.right > vw + 1 || r.left < -1)) {
      offenders.push({
        tag: el.tagName,
        cls: String(el.className || '').slice(0, 60),
        left: Math.round(r.left),
        right: Math.round(r.right),
        width: Math.round(r.width),
        height: Math.round(r.height),
        html: el.outerHTML.slice(0, 120),
      });
    }
  }
  return {
    innerWidth: vw,
    clientWidth: de.clientWidth,
    scrollWidth: de.scrollWidth,
    bodyScrollWidth: document.body.scrollWidth,
    scrollHeight: de.scrollHeight,
    clientHeight: de.clientHeight,
    horizontalScroll: de.scrollWidth > de.clientWidth + 1 || document.body.scrollWidth > de.clientWidth + 1,
    offenders: offenders.slice(0, 10),
  };
})()`

const SNAPSHOT_FN = `(inSelector) => {
  const el = document.activeElement;
  if (!el || el === document.body) return { body: true };
  if (!el.dataset.m6cTabId) {
    window.__m6cTabSeq = (window.__m6cTabSeq || 0) + 1;
    el.dataset.m6cTabId = String(window.__m6cTabSeq);
  }
  const r = el.getBoundingClientRect();
  let ring = false;
  for (let n = 0, e = el; n < 4 && e; n += 1, e = e.parentElement) {
    const s = getComputedStyle(e);
    if (s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) >= 1) {
      ring = true;
      break;
    }
    if (s.boxShadow && s.boxShadow !== 'none') {
      ring = true;
      break;
    }
  }
  const cs = getComputedStyle(el);
  const text = String(el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || '')
    .trim()
    .replace(/\\s+/g, ' ')
    .slice(0, 40);
  return {
    body: false,
    id: el.dataset.m6cTabId,
    tag: el.tagName,
    cls: String(typeof el.className === 'string' ? el.className : '').slice(0, 80),
    text,
    role: el.getAttribute('role'),
    rect: [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)],
    visible: r.width > 0 && r.height > 0 && r.right > 0 && r.left < window.innerWidth,
    focusVisible: el.matches(':focus-visible'),
    ring,
    outline: cs.outlineStyle + ' ' + cs.outlineWidth,
    inScope: inSelector ? Boolean(el.closest(inSelector)) : true,
  };
}`

async function main() {
  const chromePath = findChrome()
  if (!chromePath) {
    console.error('M6c BROWSER FAILED: 找不到 Chrome/Edge 可执行文件（可用 M6C_CHROME_PATH 指定）')
    process.exit(1)
  }
  if (!fs.existsSync(viteBin)) {
    console.error('M6c BROWSER FAILED: 找不到 Vite（先执行 pnpm install）: ' + viteBin)
    process.exit(1)
  }

  fs.mkdirSync(uiDir, { recursive: true })
  fs.mkdirSync(tmpDir, { recursive: true })

  const previewPort = await getFreePort()
  const harnessPort = await getFreePort()
  const debugPort = await getFreePort()
  const profileDir = path.join(tmpDir, 'm6c-chrome-profile')
  fs.rmSync(profileDir, { recursive: true, force: true })
  fs.mkdirSync(profileDir, { recursive: true })

  let preview = null
  let dev = null
  let chrome = null
  let cdp = null

  try {
    const viteLogs = []
    const spawnVite = (args) => {
      const proc = spawn(process.execPath, [viteBin, ...args], {
        cwd: desktopDir,
        stdio: ['ignore', 'pipe', 'pipe'],
        windowsHide: true,
      })
      proc.stdout.on('data', (chunk) => viteLogs.push(String(chunk)))
      proc.stderr.on('data', (chunk) => viteLogs.push(String(chunk)))
      return proc
    }
    preview = spawnVite(['preview', '--port', String(previewPort), '--strictPort', '--host', '127.0.0.1'])
    const previewUrl = 'http://127.0.0.1:' + previewPort
    await waitForHttp(previewUrl + '/')
    dev = spawnVite(['--port', String(harnessPort), '--strictPort', '--host', '127.0.0.1'])
    const harnessUrl = 'http://127.0.0.1:' + harnessPort + '/tests/m6c-dialog-harness.html'
    await waitForHttp(harnessUrl)

    chrome = spawn(
      chromePath,
      [
        '--headless=new',
        '--no-sandbox',
        '--no-proxy-server',
        '--remote-debugging-port=' + debugPort,
        '--user-data-dir=' + profileDir,
        '--no-first-run',
        '--no-default-browser-check',
        '--disable-extensions',
        '--disable-sync',
        '--disable-background-networking',
        '--window-size=960,640',
        'about:blank',
      ],
      { stdio: 'ignore', windowsHide: true },
    )

    let pageTarget = null
    const debugStart = Date.now()
    for (;;) {
      try {
        const response = await fetch('http://127.0.0.1:' + debugPort + '/json/list')
        const targets = await response.json()
        pageTarget = targets.find((target) => target.type === 'page')
        if (pageTarget) break
      } catch {
        // Chrome 尚未就绪
      }
      if (Date.now() - debugStart > 30000) throw new Error('Chrome 调试端口未就绪')
      await sleep(200)
    }

    cdp = new CdpClient(pageTarget.webSocketDebuggerUrl)
    await cdp.send('Page.enable')
    await cdp.send('Runtime.enable')

    const evaluate = async (expression) => {
      const response = await cdp.send('Runtime.evaluate', {
        expression,
        awaitPromise: true,
        returnByValue: true,
      })
      if (response.exceptionDetails) {
        const description = response.exceptionDetails.exception
          ? response.exceptionDetails.exception.description
          : response.exceptionDetails.text
        throw new Error('evaluate 失败: ' + description)
      }
      return response.result.value
    }

    const waitForExpr = async (expression, label, timeoutMs = 12000) => {
      const start = Date.now()
      for (;;) {
        try {
          if (await evaluate(expression)) return
        } catch {
          // 元素尚未渲染时继续轮询
        }
        if (Date.now() - start > timeoutMs) throw new Error('等待超时: ' + label)
        await sleep(100)
      }
    }

    const setViewport = (width, height) =>
      cdp.send('Emulation.setDeviceMetricsOverride', {
        width,
        height,
        deviceScaleFactor: 1,
        mobile: false,
      })

    const goHash = async (hash) => {
      await evaluate('location.hash = ' + JSON.stringify(hash))
    }

    const pressKey = async (key, code, virtualKeyCode, text) => {
      const params = {
        key,
        code,
        windowsVirtualKeyCode: virtualKeyCode,
        nativeVirtualKeyCode: virtualKeyCode,
      }
      await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', ...params, ...(text ? { text } : {}) })
      await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', ...params })
    }
    const pressTab = () => pressKey('Tab', 'Tab', 9)
    const pressEscape = () => pressKey('Escape', 'Escape', 27)
    const pressEnter = () => pressKey('Enter', 'Enter', 13, '\r')

    const capture = async (name, expectedWidth, expectedHeight) => {
      const shot = await cdp.send('Page.captureScreenshot', { format: 'png' })
      const buffer = Buffer.from(shot.data, 'base64')
      fs.writeFileSync(path.join(uiDir, name), buffer)
      const dims = pngSize(buffer)
      check(
        Boolean(dims) && dims.width === expectedWidth && dims.height === expectedHeight,
        '截图 ' + name + ' 尺寸应为 ' + expectedWidth + '×' + expectedHeight + '，实际 ' +
          (dims ? dims.width + '×' + dims.height : '无效 PNG'),
      )
      check(buffer.length > 3000, '截图 ' + name + ' 内容过小 (' + buffer.length + ' B)')
      evidence.screenshots.push({
        file: 'docs/ui/' + name,
        width: dims ? dims.width : 0,
        height: dims ? dims.height : 0,
        bytes: buffer.length,
      })
      console.log('[shot] docs/ui/' + name)
    }

    const auditLayout = async (label, expectedWidth) => {
      const result = await evaluate(LAYOUT_PROBE)
      evidence.layout[label] = result
      check(
        result.scrollWidth <= result.clientWidth + 1 && result.bodyScrollWidth <= result.clientWidth + 1 && !result.horizontalScroll,
        label + ': 出现横向滚动 (scrollWidth=' + result.scrollWidth + ', body=' + result.bodyScrollWidth + ', clientWidth=' + result.clientWidth + ')',
      )
      check(
        result.offenders.length === 0,
        label + ': 有内容超出视口 (offenders=' + JSON.stringify(result.offenders.slice(0, 3)) + ')',
      )
      return result
    }

    const tabAudit = async (label, options = {}) => {
      const { max = 60, inSelector = null, blur = true } = options
      await evaluate(
        `(() => {
          document.querySelectorAll('[data-m6c-tab-id]').forEach((el) => el.removeAttribute('data-m6c-tab-id'));
          window.__m6cTabSeq = 0;
          if (${blur ? 'true' : 'false'} && document.activeElement && document.activeElement.blur) document.activeElement.blur();
          return true;
        })()`,
      )
      await sleep(80)
      const snapshotExpr = `(${SNAPSHOT_FN})(${JSON.stringify(inSelector)})`
      const stops = []
      if (!blur) {
        const current = await evaluate(snapshotExpr)
        if (current && !current.body) stops.push(current)
      }
      for (let i = 0; i < max; i += 1) {
        await pressTab()
        await sleep(45)
        const snapshot = await evaluate(snapshotExpr)
        if (!snapshot || snapshot.body) continue
        if (stops.some((stop) => stop.id === snapshot.id)) break
        stops.push(snapshot)
      }
      evidence.keyboard[label] = stops.map((stop) => ({
        tag: stop.tag,
        cls: stop.cls,
        text: stop.text,
        ring: stop.ring,
        focusVisible: stop.focusVisible,
        visible: stop.visible,
        inScope: stop.inScope,
      }))
      check(stops.length > 0, label + ': Tab 未聚焦到任何元素')
      for (const stop of stops) {
        check(stop.ring, label + ': 焦点元素无可见焦点环 (' + stop.tag + '.' + stop.cls + ' "' + stop.text + '")')
        check(stop.visible, label + ': 焦点元素不可见 (' + stop.tag + '.' + stop.cls + ')')
        if (inSelector) check(stop.inScope, label + ': Tab 逃出作用域 ' + inSelector + ' (' + stop.tag + '.' + stop.cls + ')')
      }
      console.log('[tabs] ' + label + ': ' + stops.length + ' stops')
      return stops
    }

    const measureScrollPerf = async (durationMs) => {
      return evaluate(`(async () => {
        const list = document.querySelector('.archive-list');
        if (!list) throw new Error('no .archive-list');
        list.scrollTop = 0;
        await new Promise((resolve) => requestAnimationFrame(resolve));
        // 预热：先滚动 500ms，让首屏虚拟行创建 / 布局 / GC 等一次性开销在采样前发生。
        const warmStart = performance.now();
        await new Promise((resolve) => {
          function warm(now) {
            const p = Math.min(1, (now - warmStart) / 500);
            list.scrollTop = Math.floor(p * (list.scrollHeight - list.clientHeight));
            if (now - warmStart < 500) requestAnimationFrame(warm);
            else resolve();
          }
          requestAnimationFrame(warm);
        });
        list.scrollTop = 0;
        await new Promise((resolve) => requestAnimationFrame(resolve));
        await new Promise((resolve) => requestAnimationFrame(resolve));
        const firstRowBefore = (document.querySelector('.archive-row .row-name') || {}).textContent || '';
        const frames = [];
        let last = performance.now();
        const start = last;
        await new Promise((resolve) => {
          function step(now) {
            frames.push(now - last);
            last = now;
            const progress = Math.min(1, (now - start) / ${durationMs});
            list.scrollTop = Math.floor(progress * (list.scrollHeight - list.clientHeight));
            if (now - start < ${durationMs}) requestAnimationFrame(step);
            else resolve();
          }
          requestAnimationFrame(step);
        });
        frames.shift();
        const sorted = [...frames].sort((a, b) => a - b);
        const avg = frames.reduce((a, b) => a + b, 0) / Math.max(1, frames.length);
        return {
          frames: frames.length,
          avgMs: Number(avg.toFixed(2)),
          p50Ms: Number(sorted[Math.floor(sorted.length * 0.5)].toFixed(2)),
          p95Ms: Number(sorted[Math.floor(sorted.length * 0.95)].toFixed(2)),
          maxMs: Number(Math.max(...frames).toFixed(2)),
          fps: Number((1000 / avg).toFixed(1)),
          domRows: document.querySelectorAll('.archive-row').length,
          totalHeight: list.scrollHeight,
          clientHeight: list.clientHeight,
          scrollTop: Math.round(list.scrollTop),
          firstRowBefore: firstRowBefore.trim(),
          firstRowAfter: ((document.querySelector('.archive-row .row-name') || {}).textContent || '').trim(),
        };
      })()`)
    }

    const captureScrollTrace = async (durationMs) => {
      const events = []
      cdp.on('Tracing.dataCollected', (params) => {
        if (params.value) events.push(...params.value)
      })
      const completed = new Promise((resolve) => {
        cdp.on('Tracing.tracingComplete', () => resolve())
      })
      await cdp.send('Tracing.start', {
        categories: 'devtools.timeline,blink.user_timing,disabled-by-default-devtools.timeline.frame',
        transferMode: 'ReportEvents',
      })
      const raf = await measureScrollPerf(durationMs)
      await cdp.send('Tracing.end')
      await completed
      const drawFrames = events
        .filter((event) => event.name === 'DrawFrame')
        .map((event) => event.ts)
        .sort((a, b) => a - b)
      const intervals = []
      for (let i = 1; i < drawFrames.length; i += 1) intervals.push((drawFrames[i] - drawFrames[i - 1]) / 1000)
      intervals.sort((a, b) => a - b)
      const median = intervals.length > 0 ? intervals[Math.floor(intervals.length * 0.5)] : 0
      const p95 = intervals.length > 0 ? intervals[Math.floor(intervals.length * 0.95)] : 0
      return {
        raf,
        traceEventCount: events.length,
        drawFrameCount: drawFrames.length,
        medianFrameIntervalMs: Number(median.toFixed(2)),
        p95FrameIntervalMs: Number(p95.toFixed(2)),
        fpsFromDrawFrames: median > 0 ? Number((1000 / median).toFixed(1)) : 0,
      }
    }

    // ---------- 1. Home（720×480） ----------
    await setViewport(720, 480)
    await cdp.send('Page.navigate', { url: previewUrl + '/#/' })
    await waitForExpr('!!document.querySelector(".home")', 'home 渲染')
    await sleep(500)
    await auditLayout('home-720x480', 720)
    await capture('m6c-720x480-home.png', 720, 480)

    const homeStops = await tabAudit('home', { max: 40 })
    const navTexts = homeStops.slice(0, 4).map((stop) => stop.text)
    check(
      homeStops.length >= 6 && homeStops[0].tag === 'A' && homeStops[1].tag === 'A' && homeStops[2].tag === 'A' && homeStops[3].tag === 'A',
      'home: Tab 顺序应从左侧导航栏开始 (实际: ' + JSON.stringify(navTexts) + ')',
    )
    const pickStops = homeStops.filter((stop) => stop.cls.includes('dropzone') || stop.text.includes('选择文件'))
    check(pickStops.length === 1, 'home: 拖放区与“选择文件”按钮产生重复 Tab 停靠点 (' + pickStops.length + ' 个)')

    // 触发 Drop 打开 CompressDrawer（普通文件 → 新建压缩抽屉）
    await evaluate(`(() => {
      const dropzone = document.querySelector('.dropzone');
      if (!dropzone) return false;
      const data = new DataTransfer();
      data.items.add(new File(['hello'], 'note.txt', { type: 'text/plain' }));
      dropzone.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: data }));
      return true;
    })()`)
    await waitForExpr('!!document.querySelector(".ak-drawer-content")', 'CompressDrawer 打开')
    await sleep(400)
    await auditLayout('compress-drawer-720x480', 720)
    await capture('m6c-720x480-compress-drawer.png', 720, 480)
    const drawerInitial = await evaluate('Boolean(document.activeElement && document.activeElement.closest(".ak-drawer-content"))')
    check(drawerInitial, 'compress-drawer: 打开后初始焦点应在抽屉内')
    const drawerStops = await tabAudit('compress-drawer', { max: 40, inSelector: '.ak-drawer-content', blur: false })
    check(drawerStops.length >= 6, 'compress-drawer: Drawer 内可聚焦控件过少 (' + drawerStops.length + ')')
    await pressEscape()
    await waitForExpr('!document.querySelector(".ak-drawer-content")', 'Esc 关闭 Drawer', 4000)
    await sleep(150)

    // ---------- 2. Archive 100k（720×480） ----------
    const archivePath = 'D:\\Downloads\\ArchiveKit-Demo-100k.zip'
    await goHash('#/archive?path=' + encodeURIComponent(archivePath))
    await waitForExpr(
      '!!document.querySelector(".archive-list") && document.querySelectorAll(".archive-row").length > 0 && (document.querySelector(".archive-meta") || {}).innerText.includes("100000")',
      '100k 压缩包加载',
    )
    await sleep(300)
    await auditLayout('archive-720x480', 720)
    await capture('m6c-720x480-archive-100k.png', 720, 480)

    // 搜索 file → 99900 条虚拟列表（10 万条目滚动验收）
    await evaluate(`(() => {
      const input = document.querySelector('.archive-toolbar input');
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      setter.call(input, 'file');
      input.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()`)
    await waitForExpr('(document.querySelector(".search-summary") || {}).innerText.includes("99900")', '搜索 99900 条结果', 15000)
    await sleep(1000)
    await auditLayout('archive-search-720x480', 720)
    const domRows = await evaluate('document.querySelectorAll(".archive-row").length')
    check(domRows > 0 && domRows <= 60, '虚拟滚动: 搜索 10 万条时 DOM 行数应 <= 60，实际 ' + domRows)

    const perf = await measureScrollPerf(3000)
    evidence.perf.scroll = perf
    check(perf.frames > 60, 'perf: rAF 采样帧数过少 (' + perf.frames + ')')
    check(perf.fps >= 50, '100k 滚动帧率不足: ' + perf.fps + ' fps (要求 >= 50)')
    check(perf.p95Ms <= 34, '100k 滚动 p95 帧间隔过大: ' + perf.p95Ms + 'ms (要求 <= 34ms)')
    check(perf.domRows <= 60, '虚拟滚动未生效: 滚动时 DOM 行数 ' + perf.domRows + ' (要求 <= 60)')
    check(perf.totalHeight >= 3000000, '100k 搜索列表总高度异常: ' + perf.totalHeight + 'px')
    check(perf.firstRowAfter !== perf.firstRowBefore && perf.scrollTop > 1000000, '100k 列表滚动未到达远端条目')
    console.log('[perf] raf fps=' + perf.fps + ' p95=' + perf.p95Ms + 'ms domRows=' + perf.domRows + ' totalHeight=' + perf.totalHeight)

    const trace = await captureScrollTrace(1500)
    evidence.perf.trace = trace
    check(trace.drawFrameCount >= 20, 'perf trace: DrawFrame 帧数过少 (' + trace.drawFrameCount + ')')
    console.log(
      '[perf] trace DrawFrame=' + trace.drawFrameCount + ' median=' + trace.medianFrameIntervalMs + 'ms fpsFromDrawFrames=' + trace.fpsFromDrawFrames,
    )

    await evaluate('document.querySelector(".archive-list").scrollTop = Math.floor(document.querySelector(".archive-list").scrollHeight * 0.5)')
    await sleep(250)
    await capture('m6c-720x480-archive-100k-search.png', 720, 480)

    // 解压全部 Popover：窄屏下不得溢出、样式必须生效、Esc 可关闭
    await waitForExpr(
      'Boolean([...document.querySelectorAll("button")].find((b) => b.innerText.includes("解压全部") && !b.disabled))',
      '解压全部按钮可用',
    )
    await evaluate(`(() => {
      const button = [...document.querySelectorAll('button')].find((b) => b.innerText.includes('解压全部') && !b.disabled);
      button.click();
      return true;
    })()`)
    await waitForExpr('!!document.querySelector(".ak-popover")', 'Popover 打开')
    await sleep(350)
    const popover = await evaluate(`(() => {
      const el = document.querySelector('.ak-popover');
      if (!el) return null;
      const cs = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      const children = [...el.querySelectorAll('dd, button, .popover-title')].map((child) => {
        const q = child.getBoundingClientRect();
        return { cls: String(child.className || child.tagName), left: Math.round(q.left), right: Math.round(q.right) };
      });
      return {
        left: Math.round(r.left),
        right: Math.round(r.right),
        top: Math.round(r.top),
        width: Math.round(r.width),
        minWidth: cs.minWidth,
        backgroundColor: cs.backgroundColor,
        boxShadow: cs.boxShadow,
        overflowChildren: children.filter((child) => child.right > r.right + 1 || child.left < r.left - 1),
      };
    })()`)
    evidence.layout.popover = popover
    check(Boolean(popover), 'popover: 未打开')
    if (popover) {
      check(popover.width >= 240, 'popover: 宽度过窄 (' + popover.width + 'px，期望 >= 240)')
      check(popover.left >= 0 && popover.right <= 720, 'popover: 超出 720×480 视口 (left=' + popover.left + ', right=' + popover.right + ')')
      check(
        popover.backgroundColor !== 'rgba(0, 0, 0, 0)' && popover.backgroundColor !== 'transparent',
        'popover: 背景样式未生效 (' + popover.backgroundColor + ')',
      )
      check(popover.boxShadow !== 'none', 'popover: 阴影样式未生效')
      check(popover.overflowChildren.length === 0, 'popover: 子元素溢出弹层边界 (' + JSON.stringify(popover.overflowChildren.slice(0, 3)) + ')')
    }
    await auditLayout('archive-popover-720x480', 720)
    await capture('m6c-720x480-extract-popover.png', 720, 480)
    await pressEscape()
    await waitForExpr('!document.querySelector(".ak-popover")', 'Esc 关闭 Popover', 4000)
    await sleep(150)

    // 开始解压 → 任务页（TaskCard）
    await evaluate(`(() => {
      const button = [...document.querySelectorAll('button')].find((b) => b.innerText.includes('解压全部') && !b.disabled);
      button.click();
      return true;
    })()`)
    await waitForExpr('!!document.querySelector(".ak-popover")', 'Popover 再次打开')
    await sleep(250)
    await evaluate(`(() => {
      const button = [...document.querySelectorAll('.ak-popover button')].find((b) => b.innerText.includes('开始解压'));
      button.click();
      return true;
    })()`)
    await waitForExpr('!!document.querySelector(".tasks-page") && !!document.querySelector(".task-card")', '任务页出现 TaskCard', 8000)
    await sleep(250)
    await auditLayout('tasks-720x480', 720)
    await capture('m6c-720x480-tasks.png', 720, 480)
    await tabAudit('tasks', { max: 30 })

    // ---------- 3. Settings（720×480） ----------
    await goHash('#/settings')
    await waitForExpr('!!document.querySelector(".settings-page")', 'settings 渲染')
    await sleep(500)
    await auditLayout('settings-720x480', 720)
    await capture('m6c-720x480-settings.png', 720, 480)
    await tabAudit('settings', { max: 50 })
    await evaluate(`(() => {
      const option = [...document.querySelectorAll('.ak-segmented-item')].find((el) => el.innerText.trim() === '自定义文件夹');
      if (option) option.click();
      return Boolean(option);
    })()`)
    await waitForExpr('!!document.querySelector(".dir-row")', '自定义文件夹输入行')
    await sleep(250)
    await auditLayout('settings-custom-720x480', 720)
    await capture('m6c-720x480-settings-custom.png', 720, 480)

    // ---------- 4. MiniProgress（420×180） ----------
    await setViewport(420, 180)
    await goHash('#/mini')
    await waitForExpr('!!document.querySelector(".mini")', 'mini 渲染')
    await sleep(400)
    const miniLayout = await auditLayout('mini-420x180', 420)
    check(miniLayout.scrollHeight <= 180 + 1, 'mini: 出现纵向滚动 (scrollHeight=' + miniLayout.scrollHeight + ')')
    const miniHasTask = await evaluate('!!document.querySelector(".mini .task-card")')
    check(miniHasTask, 'mini: 应展示上一个内存任务卡片（单张任务卡片）')
    await capture('m6c-420x180-mini.png', 420, 180)

    // ---------- 5. Dialog（Esc 关闭 + 焦点回归） ----------
    await setViewport(720, 480)
    await cdp.send('Page.navigate', { url: harnessUrl })
    await waitForExpr('Boolean(document.getElementById("open-dialog"))', 'Dialog harness 渲染')
    await sleep(300)
    await evaluate('(() => { document.activeElement && document.activeElement.blur && document.activeElement.blur(); return true })()')
    await pressTab()
    await sleep(80)
    const firstFocusId = await evaluate('document.activeElement ? document.activeElement.id : ""')
    check(firstFocusId === 'open-dialog', 'dialog harness: 首个 Tab 焦点应为 #open-dialog，实际 ' + JSON.stringify(firstFocusId))
    await pressEnter()
    await waitForExpr('!!document.querySelector(".ak-dialog-content")', 'Dialog 打开', 4000)
    await sleep(350)
    const dialogFocusInside = await evaluate('Boolean(document.activeElement && document.activeElement.closest(".ak-dialog-content"))')
    check(dialogFocusInside, 'dialog: 打开后焦点应进入 Dialog')
    await auditLayout('dialog-720x480', 720)
    await capture('m6c-720x480-dialog.png', 720, 480)
    await tabAudit('dialog', { max: 20, inSelector: '.ak-dialog-content', blur: false })
    await pressEscape()
    await waitForExpr('!document.querySelector(".ak-dialog-content")', 'Esc 关闭 Dialog', 4000)
    await waitForExpr('Boolean(document.activeElement && document.activeElement.id === "open-dialog")', 'Dialog 关闭后焦点回到触发按钮', 2500)
    await sleep(100)

    // ---------- 汇总 ----------
    evidence.issueCount = issues.length
    fs.writeFileSync(path.join(uiDir, 'm6c-report.json'), JSON.stringify(evidence, null, 2) + '\n', 'utf8')

    if (issues.length > 0) {
      console.log('M6c BROWSER FAILED: ' + issues.length + ' issue(s)')
      process.exitCode = 1
    } else {
      console.log('M6c BROWSER PASSED')
      process.exitCode = 0
    }
    if (issues.length > 0) {
      console.log('--- vite log tail ---')
      console.log(viteLogs.join('').split('\n').slice(-10).join('\n'))
    }
  } finally {
    if (cdp) cdp.close()
    for (const proc of [chrome, preview, dev]) {
      if (proc && !proc.killed) {
        try {
          proc.kill()
        } catch {
          // ignore
        }
      }
    }
  }
}

main().catch((error) => {
  console.error('M6c BROWSER ERROR:', error && error.stack ? error.stack : error)
  process.exit(1)
})