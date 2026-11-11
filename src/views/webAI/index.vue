<template>
  <div class="dashboard flex-col">
    <div class="toolbar">
      <el-button type="success" size="small" :icon="Plus" @click="openAddDialog">新增</el-button>
      <div class="toolbar__filter">
        <span class="toolbar__label">AI列表</span>
        <div class="toolbar__sites">
          <el-button
            v-for="item in siteList"
            :key="item.id"
            type="primary"
            size="small"
            round
            :plain="!item.visible"
            @click="toggleSite(item)"
          >
            {{ item.title }}
          </el-button>
        </div>
      </div>
    </div>
    <div ref="containerRef" class="panes" :class="{ 'is-resizing': resizing }">
      <template v-for="item in siteList" :key="item.id">
        <div
          class="ai-pane"
          :class="{ 'is-hidden': !item.visible, 'has-handle': item.visible && hasNext(item) }"
          :style="{ width: item.visible ? `${item.width}%` : '0%' }"
        >
          <el-dropdown trigger="contextmenu" @command="openEditDialog(item)" @visible-change="onPopperToggle">
            <div class="ai-pane__header" title="右键可编辑标题和地址">
              <span class="ai-pane__dot" :style="{ background: item.color }"></span>
              <span class="ai-pane__title">{{ item.title }}</span>
            </div>
            <template #dropdown>
              <el-dropdown-menu>
                <el-dropdown-item command="edit" :icon="EditPen">编辑标题和地址</el-dropdown-item>
              </el-dropdown-menu>
            </template>
          </el-dropdown>
          <Webview :ref="(el) => setWebviewRef(el, item.id)" :src="item.src" :useragent="weixinUserAgent" />
          <div
            v-if="item.visible && hasNext(item)"
            class="resize-handle"
            :class="{ 'is-active': activeDragId === item.id }"
            title="拖拽调整宽度"
            @mousedown.prevent="startResize($event, item)"
          ></div>
        </div>
      </template>
      <div v-if="resizing" class="resize-mask"></div>
    </div>
    <div class="composer">
      <div class="composer__tip">输入后按回车同时发送到全部 {{ siteList.length }} 个 AI 页面，Shift + Enter 换行</div>
      <div class="composer__row">
        <el-input
          ref="inputRef"
          v-model="input"
          class="composer__input"
          type="textarea"
          resize="none"
          clearable
          :autosize="{ minRows: 2, maxRows: 5 }"
          placeholder="请输入内容，回车同时发送到所有 AI 页面"
          @keydown.enter="onEnter"
        ></el-input>
        <el-button type="primary" class="composer__send" :icon="Position" :disabled="!input.trim()" @click="onEnter()"> 发送 </el-button>
      </div>
    </div>

    <el-dialog v-model="siteDialog.visible" :title="siteDialog.mode === 'add' ? '新增 AI 页面' : '编辑标题和地址'" width="460px" append-to-body @open="suspendPanes" @closed="resumePanes">
      <el-form label-width="56px" @submit.prevent>
        <el-form-item label="标题">
          <el-input v-model="siteDialog.title" maxlength="20" clearable placeholder="如：DeepSeek" @keyup.enter="confirmDialog"></el-input>
        </el-form-item>
        <el-form-item label="地址">
          <el-input v-model="siteDialog.src" clearable placeholder="https://example.com/chat" @keyup.enter="confirmDialog"></el-input>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="siteDialog.visible = false">取消</el-button>
        <el-button type="primary" :disabled="!dialogValid" @click="confirmDialog">确定</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script lang="ts" setup>
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { EditPen, Plus, Position } from "@element-plus/icons-vue";
import Webview from "../../components/TauriWebview/index.vue";
import { weixinUserAgent } from "../../config/constant";
import { message } from "../../utils/message";
import { resumePanes, suspendPanes } from "../../utils/paneSuspend";

defineOptions({ name: "WebAIIndex" });

const input = ref("");
const inputRef = ref();

/** 调色板：新增站点标题前圆点颜色 */
const PALETTE = ["#4d6bfe", "#615ced", "#2932e1", "#3859ff", "#3b7cff", "#00b96b", "#f56c6c", "#e6a23c", "#9c27b0", "#009688"];

/** Webview 包装组件通过 defineExpose 暴露出来的能力 */
interface WebviewExpose {
  exec: (code: string) => Promise<void>;
  guestReady: boolean;
  /** 聚焦 guest 页面内容 */
  focus: () => Promise<void>;
}

/** 站点记录：支持新增/编辑/显隐，并持久化到 localStorage */
interface SiteRecord {
  id: string;
  /** 标题：展示在每个 webview 上方，右键可编辑 */
  title: string;
  /** 页面地址，右键可编辑 */
  src: string;
  /** 标题前小圆点颜色（仅用于区分站点） */
  color: string;
  /** 是否显示：隐藏时宽度置 0 但保留渲染（不销毁 webview） */
  visible: boolean;
  /** 栏宽（%），隐藏时保留数值便于恢复 */
  width: number;
}

/** 注入脚本需要的站点配置（按地址动态解析） */
interface SiteFillConfig {
  /** 输入框候选选择器：按序尝试，命中外层节点会自动下钻查找可编辑元素 */
  selectors: string[];
  /** 发送按钮选择器（可选）：填入后等它解除禁用，确认框架已同步内部状态 */
  sendButtonSelectors?: string[];
}

const STORAGE_KEY = "webai-sites";

/** 默认站点列表（本地无缓存时使用） */
const DEFAULT_SITES: SiteRecord[] = [
  { id: "deepseek", title: "DeepSeek", src: "https://chat.deepseek.com/", color: "#4d6bfe", visible: true, width: 20 },
  { id: "qianwen", title: "通义千问", src: "https://www.qianwen.com/chat", color: "#615ced", visible: true, width: 20 },
  { id: "wenxin", title: "文心一言", src: "https://wenxin.baidu.com/", color: "#2932e1", visible: true, width: 20 },
  { id: "chatglm", title: "智谱清言", src: "https://chatglm.cn/main/alltoolsdetail?lang=zh", color: "#3859ff", visible: true, width: 20 },
  { id: "doubao", title: "豆包", src: "https://www.doubao.com/chat/", color: "#3b7cff", visible: true, width: 20 }
];

/** 从本地存储读取站点列表；无缓存或解析失败时退回默认列表 */
function loadSites(): SiteRecord[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed) && parsed.length) {
        return parsed
          .filter((it) => it && typeof it.title === "string" && typeof it.src === "string")
          .map((it, index) => ({
            id: String(it.id || `site-${index}`),
            title: it.title,
            src: it.src,
            color: typeof it.color === "string" ? it.color : PALETTE[index % PALETTE.length],
            visible: it.visible !== false,
            width: typeof it.width === "number" && it.width > 0 ? it.width : 0
          }));
      }
    }
  } catch {
    /* 解析失败时退回默认列表 */
  }
  return DEFAULT_SITES.map((it) => ({ ...it }));
}

const siteList = ref<SiteRecord[]>(loadSites());

/** 可见站点（顶部按钮的选中项 = 显示项） */
const visibleSites = computed(() => siteList.value.filter((item) => item.visible));

/** 点击站点按钮切换显示 / 隐藏 */
function toggleSite(item: SiteRecord) {
  item.visible = !item.visible;
  rebalance();
  saveSites();
}

/** 生成新站点 id */
function genId() {
  return Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
}

/** 把可见栏的宽度比例归一到合计 100%（宽度为 0 的栏先按剩余栏均分） */
function rebalance() {
  const visible = siteList.value.filter((item) => item.visible);
  if (!visible.length) return;
  let sum = visible.reduce((acc, item) => acc + Math.max(item.width, 0), 0);
  if (sum <= 0) {
    visible.forEach((item) => (item.width = 100 / visible.length));
    return;
  }
  // 新加/重新显示但尚无有效宽度的栏，先均分再归一
  const zeros = visible.filter((item) => item.width <= 0);
  if (zeros.length) {
    const share = sum / Math.max(visible.length - zeros.length, 1);
    zeros.forEach((item) => (item.width = share));
    sum = visible.reduce((acc, item) => acc + item.width, 0);
  }
  visible.forEach((item) => (item.width = (item.width / sum) * 100));
}

/** 站点列表持久化到本地存储 */
function saveSites() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(siteList.value.map(({ id, title, src, color, visible, width }) => ({ id, title, src, color, visible, width }))));
  } catch {
    /* 写入失败不影响使用 */
  }
}

// ==================== 新增 / 编辑弹窗 ====================

const siteDialog = ref({
  visible: false,
  mode: "add" as "add" | "edit",
  id: "",
  title: "",
  src: ""
});

const dialogValid = computed(() => !!siteDialog.value.title.trim() && /^https?:\/\/.+/i.test(siteDialog.value.src.trim()));

function openAddDialog() {
  siteDialog.value.mode = "add";
  siteDialog.value.id = "";
  siteDialog.value.title = "";
  siteDialog.value.src = "";
  siteDialog.value.visible = true;
}

/** 右键标题 → 编辑标题和地址 */
function openEditDialog(site: SiteRecord) {
  siteDialog.value.mode = "edit";
  siteDialog.value.id = site.id;
  siteDialog.value.title = site.title;
  siteDialog.value.src = site.src;
  siteDialog.value.visible = true;
}

function confirmDialog() {
  if (!dialogValid.value) return;
  const title = siteDialog.value.title.trim();
  const src = siteDialog.value.src.trim();
  if (siteDialog.value.mode === "add") {
    // 新增站点默认显示，宽度为 0 由 rebalance 按剩余栏均分
    siteList.value.push({ id: genId(), title, src, color: PALETTE[siteList.value.length % PALETTE.length], visible: true, width: 0 });
    rebalance();
  } else {
    const target = siteList.value.find((item) => item.id === siteDialog.value.id);
    if (target) {
      target.title = title;
      target.src = src;
    }
  }
  siteDialog.value.visible = false;
  saveSites();
}

/**
 * 下拉 / 右键菜单开合：原生子 webview 会盖住 DOM 浮层，展开期间临时隐藏所有 webview
 */
function onPopperToggle(visible: boolean) {
  if (visible) suspendPanes();
  else resumePanes();
}

// ==================== 按地址解析注入脚本配置 ====================

const GENERIC_SELECTORS = ["textarea", "[contenteditable='true']"];

/** 已知站点按地址匹配专属选择器；未知站点走通用选择器 + 启发式兜底 */
function resolveSiteConfig(src: string): SiteFillConfig {
  if (/chat\.deepseek\.com/i.test(src)) {
    // TODO: DeepSeek 真实输入框选择器待核对（失配时自动走“页面最大可见输入框”兜底）
    return { selectors: ["textarea#chat-input", "textarea", "[contenteditable='true']"] };
  }
  if (/qianwen\.com/i.test(src)) {
    // 已实测：千问输入框是 Slate.js 富文本编辑器（contenteditable div），页面上没有 textarea
    return {
      selectors: ["div[data-slate-editor='true'][data-slate-node='value']", "div[data-slate-editor='true']", "[data-testid='chat-input-content-measure'] [role='textbox']"],
      // 已实测的发送按钮：可输入时解除禁用，可作为框架就绪信号
      sendButtonSelectors: ["button[aria-label='发送消息']"]
    };
  }
  if (/wenxin\.baidu\.com/i.test(src)) {
    // 已确认的输入框类名
    return { selectors: [".chat-textarea"] };
  }
  return { selectors: GENERIC_SELECTORS };
}

/** 每个 Webview 实例按站点 id 收集 */
const webviewRefs = ref<Record<string, WebviewExpose | undefined>>({});

/** v-for 内的函数式 ref：按站点 id 收集 Webview 暴露的实例 */
function setWebviewRef(el: unknown, id: string) {
  webviewRefs.value[id] = (el ?? undefined) as WebviewExpose | undefined;
}

// ==================== 拖拽调整各栏宽度 ====================

/** 单栏最小宽度（px） */
const MIN_PANE_WIDTH = 220;
const containerRef = ref<HTMLDivElement>();
/** 是否正在拖拽（拖拽期间隐藏原生 webview 并显示遮罩，保证鼠标事件落在 DOM 上） */
const resizing = ref(false);
/** 正在拖拽的分隔条所属站点 id */
const activeDragId = ref("");
/** 结束拖拽的回调（组件卸载时兜底清理） */
let stopResize: (() => void) | null = null;

/** 站点右侧是否还有可见栏（决定是否渲染分隔条） */
function hasNext(site: SiteRecord) {
  const visible = visibleSites.value;
  const index = visible.indexOf(site);
  return index >= 0 && index < visible.length - 1;
}

/** 站点右侧的下一个可见栏 */
function nextVisible(site: SiteRecord): SiteRecord | null {
  const visible = visibleSites.value;
  const index = visible.indexOf(site);
  return index >= 0 ? (visible[index + 1] ?? null) : null;
}

/** 按住分隔条拖拽，调整左右相邻两栏的宽度 */
function startResize(e: MouseEvent, left: SiteRecord) {
  stopResize?.();
  const right = nextVisible(left);
  const container = containerRef.value;
  if (!right || !container) return;
  const totalWidth = container.clientWidth;
  if (!totalWidth) return;

  const startX = e.clientX;
  const startLeft = left.width;
  const startRight = right.width;
  const pairTotal = startLeft + startRight;
  // 最小宽度换算为百分比，且不允许超过两栏当前宽度
  const minPercent = Math.min((MIN_PANE_WIDTH / totalWidth) * 100, startLeft, startRight);

  resizing.value = true;
  activeDragId.value = left.id;

  const onMove = (ev: MouseEvent) => {
    // 鼠标键已松开（mouseup 被相邻栏的原生 webview 吞时的兜底，否则拖拽状态会卡死）
    if (ev.buttons === 0) {
      onUp();
      return;
    }
    const delta = ((ev.clientX - startX) / totalWidth) * 100;
    const nextLeft = Math.min(Math.max(startLeft + delta, minPercent), pairTotal - minPercent);
    left.width = nextLeft;
    right.width = pairTotal - nextLeft;
  };
  const onUp = () => {
    resizing.value = false;
    activeDragId.value = "";
    document.removeEventListener("mousemove", onMove);
    document.removeEventListener("mouseup", onUp);
    window.removeEventListener("blur", onUp);
    stopResize = null;
    saveSites();
  };
  stopResize = onUp;

  document.addEventListener("mousemove", onMove);
  document.addEventListener("mouseup", onUp);
  // 切换窗口 / 失焦时同样结束拖拽
  window.addEventListener("blur", onUp);
}

/** 拖拽期间原生 webview 必须先隐藏，否则鼠标事件会被它抢走 */
watch(resizing, (value) => {
  if (value) suspendPanes();
  else resumePanes();
});

onBeforeUnmount(() => {
  stopResize?.();
  if (resizing.value) resizing.value = false;
});

// 初始化时校正一次宽度比例（兼容旧缓存 / 新加站点）
rebalance();

/**
 * 生成注入脚本：在 guest 页面内一口气完成「定位输入框 → 聚焦并清空 → 写入文字 →
 * 等框架就绪 → 回车发送 → 校验是否已发送 → 退回点击发送按钮」。
 *
 * 与 Electron 版的差异：Tauri 只提供 eval（下发即返回，拿不到返回值），也拿不到
 * insertText / sendInputEvent 这类真实输入管线，因此这里把判断全部收敛到页面内，
 * 由 guest 脚本自己阅读 DOM 状态并决定是否走备用方案，结果用 console 输出排查。
 */
function buildFillAndSendScript(config: SiteFillConfig, text: string): string {
  return `
(async () => {
  const TAG = "[webAI]";
  const TEXT = ${JSON.stringify(text)};
  const SELECTORS = ${JSON.stringify(config.selectors)};
  const SEND_SELECTORS = ${JSON.stringify(config.sendButtonSelectors ?? [])};
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

  const isVisible = (node) => {
    const rect = node.getBoundingClientRect();
    const style = getComputedStyle(node);
    return rect.width > 60 && rect.height > 8 && style.display !== "none" && style.visibility !== "hidden";
  };

  const summarize = (node) => {
    const rect = node.getBoundingClientRect();
    return {
      tag: node.tagName,
      id: node.id || "",
      cls: String(node.className || "").slice(0, 120),
      ph: node.getAttribute("placeholder") || node.getAttribute("data-placeholder") || node.getAttribute("aria-label") || "",
      size: Math.round(rect.width) + "x" + Math.round(rect.height),
    };
  };

  const pick = () => {
    for (const sel of SELECTORS) {
      let hits = [];
      try { hits = Array.from(document.querySelectorAll(sel)); } catch (err) { continue; }
      for (const hit of hits) {
        const own = hit.matches("textarea, input, [contenteditable='true']")
          ? hit
          : hit.querySelector("textarea, input, [contenteditable='true']");
        // Slate 等编辑器把 contenteditable 放在外层容器上，命中内层节点时要上溯到可编辑根
        const editable = own || hit.closest("[contenteditable='true']");
        if (editable && isVisible(editable)) return { el: editable, via: sel };
      }
    }
    // 兜底：取页面上面积最大的可见可编辑元素（聊天输入框通常最大且在页面底部）
    const list = Array.from(document.querySelectorAll("textarea, [contenteditable='true']")).filter(isVisible);
    list.sort((a, b) => {
      const ra = a.getBoundingClientRect();
      const rb = b.getBoundingClientRect();
      return rb.width * rb.height - ra.width * ra.height;
    });
    return list[0] ? { el: list[0], via: "heuristic" } : null;
  };

  // 1. 定位输入框：SPA 输入框异步渲染，最多重试 10 次（约 3 秒）
  let found = null;
  for (let i = 0; i < 10 && !found; i++) {
    found = pick();
    if (!found) await sleep(300);
  }
  if (!found) {
    const debug = Array.from(document.querySelectorAll("textarea, input, [contenteditable], [role='textbox']"))
      .slice(0, 20)
      .map(summarize);
    console.warn(TAG, "未找到输入框，页面可编辑元素候选：", debug);
    return;
  }

  const el = found.el;
  window.__webAIEl = el;
  /** 富文本编辑器（Slate / ProseMirror / Lexical 等 contenteditable）走框架输入管线 */
  const rich = el.isContentEditable;
  /** 原始文本：用来判断我们写入的内容是否存在 */
  const rawText = () => ((rich ? el.textContent : el.value) || "");
  const filled = () => rawText().includes(TEXT);
  /** 有效内容：富文本要排除 placeholder 层，否则永远判非空 */
  const valueText = () => {
    if (!rich) return (el.value || "").trim();
    const clone = el.cloneNode(true);
    clone.querySelectorAll("[data-slate-placeholder], [data-placeholder], [data-slate-zero-width]").forEach((node) => node.remove());
    return (clone.textContent || "").trim();
  };

  /** 编辑区全选：表单控件用 select()，富文本用 selectAll 命令（保留在框架的编辑管线内） */
  const selectAllInside = () => {
    if (!rich) {
      el.select();
      return;
    }
    try { document.execCommand("selectAll", false, null); } catch (err) { /* ignore */ }
  };

  /**
   * 把光标落到编辑区末尾（仅富文本）。
   * 富文本必须落在框架自己的文本节点上（Slate 是 [data-slate-node="text"] 的叶子，空编辑器是长度 0 的文本节点）；
   * 若像以前那样把选区盖住整个编辑器内容再 insertText，会直接改掉框架内部结构，
   * 于是出现“文字叠在占位符上”且发送按钮不解除禁用的现象。
   */
  const placeCaretAtEnd = () => {
    if (!rich) return; // 表单控件保留上一步 select() 的整段选区，insertText 会整体替换
    const selection = window.getSelection();
    if (!selection) return;
    const range = document.createRange();
    let target = null;
    const leaves = el.querySelectorAll("[data-slate-node='text'], [data-slate-leaf], [data-lexical-text='true']");
    for (const leaf of leaves) {
      for (const child of leaf.childNodes) {
        if (child.nodeType === 3) target = child;
      }
    }
    if (!target) {
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      let node;
      while ((node = walker.nextNode())) target = node;
    }
    if (target) {
      range.setStart(target, (target.nodeValue || "").length);
      range.collapse(true);
    } else {
      range.selectNodeContents(el);
      range.collapse(false);
    }
    selection.removeAllRanges();
    selection.addRange(range);
  };

  /** 以 paste 事件写入：Slate / ProseMirror / Quill 都实现了 paste 处理，最贴近真实输入 */
  const pasteText = () => {
    try {
      const data = new DataTransfer();
      data.setData("text/plain", TEXT);
      el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true, composed: true }));
      return true;
    } catch (err) {
      return false;
    }
  };

  el.focus();

  // 2. 清空旧草稿：富文本用「全选 + delete」走浏览器编辑管线，框架能同步内部模型
  if (valueText()) {
    selectAllInside();
    if (rich) {
      try { document.execCommand("delete", false, null); } catch (err) { /* ignore */ }
    }
    await sleep(80);
  }

  // 3. 写入文字：光标落到末尾 → paste 事件 → 光标处 insertText → beforeinput → 原生 setter（仅表单控件）
  if (!filled()) {
    placeCaretAtEnd();
    await sleep(60); // 等框架同步 selectionchange
    if (rich) {
      pasteText();
      await sleep(150);
    }
  }
  if (!filled()) {
    placeCaretAtEnd();
    try { document.execCommand("insertText", false, TEXT); } catch (err) { /* 部分页面禁用 execCommand */ }
    await sleep(80);
  }
  if (!filled()) {
    if (rich) {
      // 框架监听 beforeinput（如 Lexical / 自实现编辑器）
      el.dispatchEvent(new InputEvent("beforeinput", { inputType: "insertText", data: TEXT, bubbles: true, cancelable: true, composed: true }));
      el.dispatchEvent(new InputEvent("input", { inputType: "insertText", data: TEXT, bubbles: true, composed: true }));
    } else if (el.tagName === "TEXTAREA" || el.tagName === "INPUT") {
      // React/Vue 受控组件：直接赋 value 会被框架回滚，必须用原生 setter + input 事件
      const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(el, TEXT);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
  }
  if (!filled()) {
    console.warn(TAG, "文字未能进入输入框（命中 " + el.tagName + "." + String(el.className || "").slice(0, 80) + "，via: " + found.via + "）");
    return;
  }

  // 4. 等框架就绪：已配置发送按钮的站点等按钮解除禁用（说明内部 state 已同步）
  const findSendButton = () => {
    for (const sel of SEND_SELECTORS) {
      let btn = null;
      try { btn = document.querySelector(sel); } catch (err) { btn = null; }
      if (btn) return btn;
    }
    return null;
  };
  if (SEND_SELECTORS.length > 0) {
    for (let i = 0; i < 8; i++) {
      const btn = findSendButton();
      if (!btn || !btn.disabled) break;
      await sleep(150);
    }
  } else {
    await sleep(200);
  }

  // 5. 回车发送：页内合成 keydown / keypress / keyup（部分站点读 keyCode，需手动补齐）
  const fireKey = (type) => {
    const evt = new KeyboardEvent(type, { key: "Enter", code: "Enter", bubbles: true, cancelable: true, composed: true });
    Object.defineProperty(evt, "keyCode", { get: () => 13 });
    Object.defineProperty(evt, "which", { get: () => 13 });
    el.dispatchEvent(evt);
  };
  el.focus();
  fireKey("keydown");
  fireKey("keypress");
  fireKey("keyup");

  // 6. 轮询输入框文字是否消失来判断回车是否被消费
  const waitGone = async (rounds) => {
    for (let i = 0; i < rounds; i++) {
      if (!filled()) return true;
      await sleep(200);
    }
    return !filled();
  };
  if (await waitGone(6)) {
    console.info(TAG, "已填入并回车发送（输入 via: " + found.via + "）");
    return;
  }

  // 7. 回车未被消费：退回点击发送按钮（配置选择器 → 输入框附近的发送按钮）
  const nearButton = () => {
    // 只在输入框附近找，避免误点到页面其它“发送”按钮
    let scope = el.closest("form") || el.parentElement;
    for (let i = 0; i < 4 && scope; i++, scope = scope.parentElement) {
      const nodes = Array.from(scope.querySelectorAll("button, [role='button']"));
      const hit = nodes.find((node) => {
        if (node.disabled) return false;
        const label = (node.getAttribute("aria-label") || node.getAttribute("title") || node.textContent || "").trim();
        return /^(发送|send|submit)/i.test(label) && isVisible(node);
      });
      if (hit) return hit;
    }
    return null;
  };
  const btn = findSendButton() || nearButton();
  if (btn) btn.click();
  if (await waitGone(6)) {
    console.info(TAG, "已填入并点击发送按钮发送（输入 via: " + found.via + "）");
    return;
  }
  console.warn(TAG, "已填入但未能触发发送（命中 " + el.tagName + "." + String(el.className || "").slice(0, 80) + "，via: " + found.via + "）");
})()
`;
}

async function fillAndSend(site: SiteRecord, text: string) {
  const comp = webviewRefs.value[site.id];
  if (!comp?.exec) {
    console.warn(`[webAI] ${site.title}：webview 尚未就绪，已跳过`);
    return;
  }
  try {
    await comp.exec(buildFillAndSendScript(resolveSiteConfig(site.src), text));
  } catch (err) {
    console.error(`[webAI] ${site.title}：注入执行失败`, err);
  }
}

/** 公共输入框回车（或点击发送按钮）：同时填充并回车所有 webAI 页面（含隐藏的） */
async function onEnter(e?: KeyboardEvent) {
  // 中文输入法选词过程中的回车不触发发送
  if (e && (e.isComposing || e.keyCode === 229)) return;
  // Shift + Enter 换行（textarea 默认行为）
  if (e?.shiftKey) return;
  // 阻止回车在 textarea 中插入换行
  e?.preventDefault();
  const text = input.value.trim();
  if (!text) return;
  // 发送目标是全部站点（隐藏的也照发，勾选多选仅控制显示）
  const targets = siteList.value;
  if (!targets.length) {
    message.warning("站点列表为空，请先新增 AI 页面");
    return;
  }
  input.value = "";
  inputRef.value?.focus();
  await Promise.allSettled(targets.map((site) => fillAndSend(site, text)));
  inputRef.value?.focus();
}
</script>

<style scoped lang="scss">
.dashboard {
  height: 100%;
  overflow: hidden;
  background: var(--el-bg-color);
}

.toolbar {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  padding: 8px 16px;
  background: var(--el-bg-color);
  border-bottom: 1px solid var(--el-border-color-lighter);

  &__filter {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  &__label {
    font-size: 12px;
    color: var(--el-text-color-secondary);
  }

  &__sites {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
  }
}

.panes {
  position: relative;
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: hidden;

  &.is-resizing .ai-pane {
    transition: none;
  }
}

.ai-pane {
  position: relative;
  display: flex;
  flex: none;
  flex-direction: column;
  box-sizing: border-box;
  min-width: 0;
  transition: width 0.2s ease;

  /**
   * 有分隔条的栏在右侧留出 10px 纯 DOM 拖拽带。
   * 原生子 webview 是独立窗口、永远浮在 DOM 之上（z-index 无效），
   * 分隔条只要有任意部分与 webview 矩形重叠，鼠标按下就会被告给 webview，拖拽起不来。
   */
  &.has-handle {
    padding-right: 10px;

    /** 栏头底色撑到栏边缘，拖拽带只做交互区，不露白缝 */
    > :deep(.el-dropdown) {
      margin-right: -10px;
    }
  }

  /** 隐藏态：宽度置 0 但保留渲染（不销毁 webview），恢复显示时状态不丢失 */
  &.is-hidden {
    overflow: hidden;
  }

  :deep(.el-dropdown) {
    display: block;
    flex: none;
    width: 100%;
  }

  &__header {
    display: flex;
    flex: none;
    gap: 8px;
    align-items: center;
    height: 34px;
    padding: 0 12px;
    background: var(--el-fill-color-light);
    border-bottom: 1px solid var(--el-border-color-lighter);
  }

  &__dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  &__title {
    overflow: hidden;
    font-size: 13px;
    font-weight: 600;
    color: var(--el-text-color-primary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
}

.resize-handle {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 10;
  /** 宽度与 .ai-pane.has-handle 的 padding-right 一致，完全落在 DOM 空白带上 */
  width: 10px;
  cursor: col-resize;
  user-select: none;
  background: transparent;

  &::after {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    width: 1px;
    content: "";
    background: var(--el-border-color-lighter);
    transform: translateX(-50%);
    transition:
      width 0.2s,
      background-color 0.2s;
  }

  &:hover::after,
  &.is-active::after {
    width: 2px;
    background: var(--el-color-primary);
  }
}

/** 拖拽期间的透明遮罩：接管鼠标事件，避免光标滑过 webview 时丢失 mousemove */
.resize-mask {
  position: absolute;
  inset: 0;
  z-index: 100;
  cursor: col-resize;
}

.composer {
  flex-shrink: 0;
  padding: 12px 16px 14px;
  background: var(--el-bg-color);
  border-top: 1px solid var(--el-border-color-lighter);
  box-shadow: 0 -6px 18px rgba(31, 45, 61, 0.06);

  &__tip {
    margin-bottom: 8px;
    font-size: 12px;
    color: var(--el-text-color-secondary);
  }

  &__row {
    display: flex;
    gap: 12px;
    align-items: flex-end;
  }

  &__input {
    flex: 1;

    :deep(.el-textarea__inner) {
      padding: 6px 14px;
      font-size: 14px;
      line-height: 22px;
      border-radius: 10px;
      background: var(--el-fill-color-light);
      box-shadow: 0 0 0 1px var(--el-border-color) inset;
      transition:
        box-shadow 0.2s,
        background-color 0.2s;

      &:hover {
        box-shadow: 0 0 0 1px var(--el-border-color-darker) inset;
      }

      &:focus {
        background: var(--el-bg-color);
        box-shadow: 0 0 0 1.5px var(--el-color-primary) inset;
      }
    }
  }

  &__send {
    height: 56px;
    padding: 0 26px;
    font-size: 14px;
    border-radius: 10px;
  }
}
</style>
