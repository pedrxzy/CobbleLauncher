<script setup lang="ts">
import { onMounted, ref } from 'vue';
import layout from './legacy-layout.html?raw';
import { installBridge } from './bridge';
import { installCustomSelects } from "./custom-select";

const startupError = ref('');

onMounted(async () => {
  try {
    installBridge();
    installCustomSelects();
    await import('./legacy-renderer');
  } catch (error) {
    startupError.value = String(error);
  }
});
</script>

<template>
  <div class="legacy-layout" v-html="layout"></div>

  <div
    v-if="startupError"
    role="alert"
    style="position:fixed;bottom:0;left:0;background:#30191c;color:white;padding:12px;z-index:9999"
  >
    {{ startupError }}
  </div>
</template>