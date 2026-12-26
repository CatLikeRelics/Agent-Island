<script setup lang="ts">
withDefaults(defineProps<{ name: string; size?: number }>(), { size: 18 })
const paths: Record<string, string> = {
  grip: 'M10 6h.01M14 6h.01M10 12h.01M14 12h.01M10 18h.01M14 18h.01',
  note: 'M5 3h9l5 5v13H5V3Zm9 0v6h5M8 13h8m-8 4h6',
  search: 'M16 16l4 4m-2-9a7 7 0 1 1-14 0 7 7 0 0 1 14 0Z',
  list: 'M8 6h13M8 12h13M8 18h13M3 6h.1M3 12h.1M3 18h.1',
  checkbox: 'M4 4h16v16H4V4Zm4 8 3 3 5-6',
  link: 'M10 13a4 4 0 0 0 6 0l4-4a4 4 0 0 0-6-6l-2 2m2 6a4 4 0 0 0-6 0l-4 4a4 4 0 0 0 6 6l2-2',
  plug: 'M8 3v5m8-5v5M6 8h12v4a6 6 0 0 1-12 0V8Zm6 10v3',
  bolt: 'M15 2 4 14h7l-2 8 11-12h-7l2-8Z',
  mail: 'M3 5h18v14H3V5Zm0 1 9 7 9-7',
  copy: 'M9 9h12v12H9V9ZM15 9V3H3v12h6',
  plus: 'M12 5v14M5 12h14',
  edit: 'm15 4 5 5-10 10-6 1 1-6L15 4Zm-1 1 5 5',
  trash: 'M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7',
  sparkles: 'm12 3 2.3 6.7L21 12l-6.7 2.3L12 21l-2.3-6.7L3 12l6.7-2.3L12 3Z',
  arrow: 'M7 17 17 7M7 7h10v10',
  chevron: 'm9 5 7 7-7 7',
  down: 'm6 9 6 6 6-6',
  close: 'm6 6 12 12M18 6 6 18',
  refresh: 'M20 7v5h-5M4 17v-5h5M6.1 7a7 7 0 0 1 11.55-2L20 8M4 16l2.35 3A7 7 0 0 0 17.9 17',
  pin: 'm16 3 5 5-5 2-2 5-2 2-5-5 2-2 5-2 2-5ZM3 21l6-6',
  settings: 'm9.5 3-.6 2.1-2 .9-2-.5L3 9l1.5 1.6v2.8L3 15l1.9 3.5 2-.5 2 .9.6 2.1h5l.6-2.1 2-.9 2 .5L21 15l-1.5-1.6v-2.8L21 9l-1.9-3.5-2 .5-2-.9-.6-2.1h-5ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z',
  chart: 'M5 20V10m7 10V4m7 16v-7',
  clock: 'M12 8v4l3 2M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z',
  check: 'm5 12 4 4L19 6',
  info: 'M12 11v6m0-10h.01M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z',
  warning: 'm10.3 4-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.7-3l-8-14a2 2 0 0 0-3.4 0ZM12 9v4m0 4h.01',
  offline: 'm3 3 18 18M8.5 8.5a7 7 0 0 1 8 2M5 12a11 11 0 0 1 3.5-2M2 8a16 16 0 0 1 3-2m4.5-2a16 16 0 0 1 12.5 4M8.5 15.5a5 5 0 0 1 7 0M12 19h.01',
  expand: 'M8 3H3v5m13-5h5v5M3 16v5h5m13-5v5h-5',
  collapse: 'M3 8h5V3m8 0v5h5M8 21v-5H3m18 0h-5v5',
  reset: 'M3 10h5V5M4 10a8 8 0 1 1 .7 7M12 8v4l3 2',
  mouse: 'M12 3a6 6 0 0 0-6 6v6a6 6 0 0 0 12 0V9a6 6 0 0 0-6-6Zm0 0v7',
  monitor: 'M3 4h18v13H3V4Zm5 17h8m-4-4v4',
  code: 'm8 7-5 5 5 5m8-10 5 5-5 5m-5 4 2-18',
  key: 'M14 4a6 6 0 0 0-5.6 8.2L3 17.6V21h3.4v-2.6H9V16h2.6l.2-.2A6 6 0 1 0 14 4Zm2.5 3.5h.01',
  eye: 'M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Zm13 0a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z',
  drag: 'm8 4 4-3 4 3m-8 16 4 3 4-3M4 8l-3 4 3 4m16-8 3 4-3 4M12 1v22M1 12h22',
  top: 'M4 4h16M6 9h12v11H6V9Z',
  left: 'M4 4v16M9 6h11v12H9V6Z',
  right: 'M20 4v16M4 6h11v12H4V6Z',
  floating: 'M6 3H3v3m15-3h3v3M3 18v3h3m15-3v3h-3M7 9h10v6H7V9Z',
  minimize: 'M5 12h14',
  maximize: 'M5 5h14v14H5V5Z',
  restore: 'M8 8h11v11H8V8ZM5 5h3v3M5 8H2v11h11v-3',
}
</script>

<template>
  <svg :width="size" :height="size" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path :d="paths[name] || paths.sparkles" />
  </svg>
</template>
