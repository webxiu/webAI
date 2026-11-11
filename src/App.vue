<script setup lang="ts">
import WebAIPage from "./views/webAI/index.vue";
</script>

<template>
  <WebAIPage />
</template>

<style>
html,
body,
#app {
  height: 100%;
  margin: 0;
  overflow: hidden;
}

body {
  font-family: Inter, "Microsoft YaHei", Avenir, Helvetica, Arial, sans-serif;
  font-size: 14px;
  color: var(--el-text-color-primary);
  background: var(--el-bg-color);
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
}

/** flex 纵向撑满容器：webAI 页面顶层布局依赖 */
.flex-col {
  display: flex;
  flex-direction: column;
}
</style>
