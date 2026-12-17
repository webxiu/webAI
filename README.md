# WebAI

基于 Tauri 2 + Vue 3 + TypeScript + Element Plus 的桌面端 AI 聚合工具：在一个窗口里并排嵌入多个 AI 网页，用底部公共输入框把同一段提问一次性发送到所有已点亮的 AI 页面。

## 主要功能

- **多站点分栏**：预置 DeepSeek、通义千问、文心一言、智谱清言、豆包等几十个 AI 站点，可从中勾选常用站点进入顶部按钮区并分栏展示
- **拖拽调宽**：按住分栏分隔条可调整左右栏宽度，拖拽期间自动隐藏原生 webview 并显示遮罩接管鼠标事件
- **一键群发**：在底部输入框回车（Shift + Enter 换行），脚本注入到每个已点亮的 webview 中完成「定位输入框 → 清空草稿 → 写入文字 → 回车 / 点击发送」，支持富文本编辑器（Slate 等）与普通 textarea
- **站点管理**：支持新增站点、右键栏头编辑标题和地址，配置持久化到 `localStorage`
- **清理缓存**：顶部选择框旁的删除图标可清空本地缓存并刷新页面，恢复默认站点配置
- **按需创建**：未点亮过的站点不会创建原生 webview，避免预置站点全部加载占满内存；隐藏栏位只收起不销毁，保留登录态

## 技术栈

- 前端：Vue 3（`<script setup>`）、TypeScript、Vite、Element Plus、Sass
- 桌面端：Tauri 2（Rust），子 webview 通过官方 JS API 创建与定位，脚本注入经 Rust 命令 `ai_webview_eval` 转发

## 目录结构

```
src/
├── main.ts                     应用入口，注册 Element Plus
├── App.vue                     根组件
├── views/webAI/index.vue       主页面：站点栏、公共输入框、脚本注入逻辑
├── components/TauriWebview/    子 webview 包装组件（创建、定位、显隐、exec）
├── config/constant.ts          微信 UA 等常量
└── utils/                      消息提示、浮层期间挂起原生 webview
src-tauri/
└── src/lib.rs                  Rust 命令（ai_webview_eval 等）
```

## 运行与打包

```bash
# 安装依赖
yarn install

# 开发运行
yarn tauri dev

# 打包发布（必须使用 tauri CLI，不要直接 cargo build --release）
yarn tauri build
```

## 推荐开发环境

- [VS Code](https://code.visualstudio.com/) + [Vue - Official](https://marketplace.visualstudio.com/items?itemName=Vue.volar) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
