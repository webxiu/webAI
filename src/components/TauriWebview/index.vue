<template>
  <div ref="hostRef" class="tauri-webview"></div>
</template>

<script lang="ts">
/**
 * 模块级自增序号：label 必须在整个应用内唯一。
 * 放在 <script setup> 里会变成“每个组件实例各自从 0 开始”，并发创建时容易撞出同名 label，
 * Tauri 会直接创建失败（整栏空白）。
 */
let labelSeq = 0;
</script>

<script lang="ts" setup>
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Webview } from "@tauri-apps/api/webview";
import { LogicalPosition, LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import { panesSuspended } from "../../utils/paneSuspend";

interface Props {
  /** 页面地址：变化时重建子 webview（JS API 没有 navigate，重建最省事且状态干净） */
  src: string;
  useragent?: string;
}
const props = defineProps<Props>();

/**
 * 占位元素：Tauri 的子 webview 是原生视图，浮在宿主页面之上、不参与 DOM 布局，
 * 只能按占位元素的包围盒同步位置与尺寸。
 */
const hostRef = ref<HTMLDivElement>();

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** 当前子 webview 实例 */
let webview: Webview | null = null;
/** 实例代数：重建 / 卸载后让旧的异步回调失效 */
let generation = 0;
/** 创建失败后的重试次数（上限内自动重建，避免偶发失败变成永久空白栏） */
const MAX_CREATE_RETRY = 3;
let createAttempt = 0;
let retryTimer: number | undefined;
/** 最后一次下发的包围盒，避免无变化时重复 IPC */
const lastBox: Box = { x: Number.NaN, y: Number.NaN, width: Number.NaN, height: Number.NaN };
/** 当前原生视图是否处于可见态（隐藏后不重复调用 hide） */
let shown = false;
/** 页面是否已就绪：就绪前注入脚本会落到空白文档上，不可靠 */
const guestReady = ref(false);
let readyTimer: number | undefined;
let frame = 0;
let observer: ResizeObserver | null = null;

/**
 * 读取占位元素的窗口内逻辑坐标。
 * 子 webview 的 x/y 以窗口客户区（即主 webview 视口）左上角为原点，与 getBoundingClientRect()
 * 的坐标系一致（CSS 像素 = 逻辑像素），因此无需任何偏移修正。
 */
function measure(): Box | null {
  const el = hostRef.value;
  if (!el) return null;
  const rect = el.getBoundingClientRect();
  return {
    x: Math.round(rect.left),
    y: Math.round(rect.top),
    width: Math.max(1, Math.round(rect.width)),
    height: Math.max(1, Math.round(rect.height)),
  };
}

/** 把多次触发的同步请求合并到一帧内，避免拖拽 / 过渡期间 IPC 风暴 */
function scheduleSync() {
  if (frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    void sync();
  });
}

/** 按占位元素当前包围盒同步原生视图；宽度归零或浮层打开时隐藏 */
async function sync() {
  const wv = webview;
  if (!wv) return;
  const box = measure();
  if (!box) return;

  // 栏位被隐藏（宽度置 0）或弹窗 / 下拉 / 拖拽期间：原生视图会盖住 DOM 浮层，先隐藏
  if (panesSuspended.value || box.width < 4 || box.height < 4) {
    await hide(wv);
    return;
  }

  try {
    if (lastBox.x !== box.x || lastBox.y !== box.y) {
      await wv.setPosition(new LogicalPosition(box.x, box.y));
      lastBox.x = box.x;
      lastBox.y = box.y;
    }
    if (lastBox.width !== box.width || lastBox.height !== box.height) {
      await wv.setSize(new LogicalSize(box.width, box.height));
      lastBox.width = box.width;
      lastBox.height = box.height;
    }
  } catch (err) {
    console.warn("[tauri-webview] 同步位置尺寸失败", err);
  }

  if (!shown) {
    shown = true;
    try {
      await wv.show();
    } catch (err) {
      console.warn("[tauri-webview] 显示失败", err);
    }
  }
}

async function hide(wv: Webview) {
  if (!shown) return;
  shown = false;
  try {
    await wv.hide();
  } catch (err) {
    console.warn("[tauri-webview] 隐藏失败", err);
  }
}

/** 创建子 webview：等效 Electron 的 <webview src> */
async function create() {
  destroy();
  // 浮层打开期间先不创建，避免原生视图一瞬间盖住弹窗；关闭浮层时 watch 会重新建
  if (panesSuspended.value) return;
  const box = measure();
  if (!box) return;
  const gen = generation;

  const wv = new Webview(getCurrentWindow(), `ai-${Date.now().toString(36)}-${labelSeq++}`, {
    url: props.src,
    x: box.x,
    y: box.y,
    width: box.width,
    height: box.height,
    userAgent: props.useragent,
    focus: false,
  });
  webview = wv;
  shown = true;
  lastBox.x = box.x;
  lastBox.y = box.y;
  lastBox.width = box.width;
  lastBox.height = box.height;

  try {
    await new Promise<void>((resolve, reject) => {
      // 子 webview 创建是异步的，需等 created / error 事件才能操作它
      void wv.once("tauri://created", () => resolve());
      void wv.once("tauri://error", (event) => reject(new Error(String(event.payload))));
    });
  } catch (err) {
    console.error(`[tauri-webview] 创建失败：${props.src}`, err);
    if (webview === wv) {
      webview = null;
      shown = false;
    }
    // 有限重试：创建过程可能因资源 / 时序问题失败，失败不重试会直接留白
    if (gen === generation && createAttempt < MAX_CREATE_RETRY) {
      createAttempt += 1;
      retryTimer = window.setTimeout(() => {
        if (gen === generation) void create();
      }, 600);
    }
    return;
  }

  if (gen !== generation) return;
  createAttempt = 0;
  // 页面首屏加载需要时间，稍等再放开注入（脚本自身还有重试兜底）
  readyTimer = window.setTimeout(() => {
    if (gen === generation) guestReady.value = true;
  }, 800);
  scheduleSync();
}

/** 关闭子 webview 并复位状态 */
function destroy() {
  generation += 1;
  if (readyTimer) {
    clearTimeout(readyTimer);
    readyTimer = undefined;
  }
  if (retryTimer) {
    clearTimeout(retryTimer);
    retryTimer = undefined;
  }
  guestReady.value = false;
  const wv = webview;
  webview = null;
  shown = false;
  lastBox.x = Number.NaN;
  lastBox.y = Number.NaN;
  lastBox.width = Number.NaN;
  lastBox.height = Number.NaN;
  if (wv) {
    wv.close().catch((err) => console.warn("[tauri-webview] 关闭失败", err));
  }
}

/** 在子 webview 内执行 JS：JS API 无入口，转由 Rust 命令转发 */
async function exec(code: string): Promise<void> {
  const wv = webview;
  if (!wv || !guestReady.value) {
    throw new Error("webview 尚未就绪");
  }
  await invoke("ai_webview_eval", { label: wv.label, script: code });
}

/** 清除当前页面缓存（cookie / session / localStorage 等）并刷新页面 */
async function clearCache(): Promise<void> {
  const wv = webview;
  if (!wv) {
    throw new Error("webview 尚未创建");
  }
  await invoke("ai_webview_clear_cache", { label: wv.label });
}

/** 把焦点交给子 webview 内的页面 */
async function focus() {
  try {
    await webview?.setFocus();
  } catch (err) {
    console.warn("[tauri-webview] 聚焦失败", err);
  }
}

onMounted(async () => {
  observer = new ResizeObserver(() => scheduleSync());
  if (hostRef.value) observer.observe(hostRef.value);
  window.addEventListener("resize", scheduleSync);
  window.addEventListener("scroll", scheduleSync, true);
  window.addEventListener("scroll", scheduleSync);
  await create();
});

watch(
  () => props.src,
  () => {
    void create();
  }
);

watch(panesSuspended, () => {
  if (panesSuspended.value) {
    scheduleSync();
  } else if (!webview) {
    // 浮层关闭后才建/恢复显示
    void create();
  } else {
    scheduleSync();
  }
});

onBeforeUnmount(() => {
  observer?.disconnect();
  observer = null;
  window.removeEventListener("resize", scheduleSync);
  window.removeEventListener("scroll", scheduleSync, true);
  window.removeEventListener("scroll", scheduleSync);
  if (frame) {
    cancelAnimationFrame(frame);
    frame = 0;
  }
  destroy();
});

defineExpose({ exec, guestReady, focus, clearCache });
</script>

<style scoped>
.tauri-webview {
  flex: 1;
  width: 100%;
  min-height: 0;
  background: var(--el-bg-color, #fff);
}
</style>
