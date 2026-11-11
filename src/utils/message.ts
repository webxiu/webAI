import { ElMessage } from "element-plus";

type MessageType = "success" | "warning" | "info" | "error";

function show(type: MessageType, content: string) {
  ElMessage({ type, message: content, grouping: true });
}

/** 轻量消息封装：沿用 Electron 版页面的 `message.xxx()` 调用风格 */
export const message = {
  success: (content: string) => show("success", content),
  warning: (content: string) => show("warning", content),
  info: (content: string) => show("info", content),
  error: (content: string) => show("error", content),
};
