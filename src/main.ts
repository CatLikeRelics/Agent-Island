import { createApp, defineAsyncComponent } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import UsageStatsView from './components/UsageStatsView.vue'
import PeripheralSettings from './components/PeripheralSettings.vue'
import UpdateProgressView from './components/UpdateProgressView.vue'
import './styles/tokens.css'
import './styles/app.css'
import './styles/docked-panel.css'
import './styles/mail.css'
import './styles/desktop.css'
import './styles/detail-readability.css'
import './styles/display-settings.css'
import './styles/docked-typography.css'
import './styles/usage-stats.css'
import './styles/memos.css'
import { isDesktop } from './desktop/bridge'

// The native statistics window loads the same bundle with ?view=usage-stats and
// must not mount the floating island, its polling, pointer pass-through or mail UI.
const usageStatsView = new URLSearchParams(window.location.search).get('view') === 'usage-stats'
const peripheralsView = new URLSearchParams(window.location.search).get('view') === 'peripherals'
const updateProgressView = new URLSearchParams(window.location.search).get('view') === 'update-progress'
const memosView = new URLSearchParams(window.location.search).get('view') === 'memos'
if (memosView && isDesktop) {
  document.documentElement.classList.add('memo-window-mode')
  document.title = '备忘录 · Agent Island'
  const MemoLibrary = defineAsyncComponent(() => import('./components/MemoLibrary.vue'))
  createApp(MemoLibrary, { standalone: true }).use(createPinia()).mount('#app')
} else if (usageStatsView) {
  document.documentElement.classList.add('usage-stats-mode')
  document.title = '模型调用统计 · Agent Island'
  createApp(UsageStatsView).mount('#app')
} else if (peripheralsView) {
  document.documentElement.classList.add('peripheral-settings-mode')
  document.title = '外设电量 · Agent Island'
  createApp(PeripheralSettings).mount('#app')
} else if (updateProgressView) {
  document.documentElement.classList.add('update-progress-mode')
  document.title = 'Agent Island 更新'
  createApp(UpdateProgressView).mount('#app')
} else {
  if (isDesktop) document.documentElement.classList.add('native-mode')
  createApp(App).use(createPinia()).mount('#app')
}
