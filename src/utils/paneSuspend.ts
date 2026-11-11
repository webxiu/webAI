import { ref } from "vue";

/**
 * 原生子 webview 永远盖在宿主 DOM 之上，弹窗 / 下拉浮层 / 右键菜单 / 拖拽分隔条
 * 一旦与它重叠就会被遮住甚至抢走鼠标事件，所以这些场景要临时隐藏全部子 webview。
 * 用计数支持嵌套（例如弹窗里再展开下拉）。
 */
let count = 0;

/** 为 true 时所有 webview 包装组件临时隐藏原生视图 */
export const panesSuspended = ref(false);

export function suspendPanes() {
  count += 1;
  panesSuspended.value = true;
}

export function resumePanes() {
  count = Math.max(count - 1, 0);
  if (!count) panesSuspended.value = false;
}
