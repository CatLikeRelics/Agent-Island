<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import DOMPurify from 'dompurify'
import { EditorContent, useEditor } from '@tiptap/vue-3'
import StarterKit from '@tiptap/starter-kit'
import TaskList from '@tiptap/extension-task-list'
import TaskItem from '@tiptap/extension-task-item'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ html: string; disabled: boolean }>()
const emit = defineEmits<{ change: [html: string, text: string] }>()
const editor = useEditor({
  extensions: [StarterKit.configure({ heading: { levels: [2, 3] }, link: { openOnClick: false, defaultProtocol: 'https' } }), TaskList, TaskItem],
  content: DOMPurify.sanitize(props.html, { USE_PROFILES: { html: true } }),
  editable: !props.disabled,
  editorProps: { attributes: { 'aria-label': '备忘录正文', role: 'textbox', 'aria-multiline': 'true' } },
  onUpdate({ editor: current }) {
    emit('change', current.getHTML(), current.getText().replace(/\s+/gu, ' ').trim())
  },
})
watch(() => props.disabled, disabled => editor.value?.setEditable(!disabled, false))

const linkOpen = ref(false)
const linkValue = ref('')
const linkInput = ref<HTMLInputElement>()

async function editLink() {
  linkValue.value = editor.value?.getAttributes('link').href ?? ''
  linkOpen.value = true
  await nextTick()
  linkInput.value?.focus()
}
function setLink() {
  const current = editor.value
  if (!current || props.disabled) return
  const href = linkValue.value.trim()
  if (href) current.chain().focus().extendMarkRange('link').setLink({ href }).run()
  else current.chain().focus().extendMarkRange('link').unsetLink().run()
  linkOpen.value = false
}
</script>

<template>
  <div class="memo-format-bar" role="group" aria-label="正文格式">
    <button class="icon-button" :class="{ active: editor?.isActive('bold') }" :aria-pressed="!!editor?.isActive('bold')" aria-label="加粗" title="加粗 (Ctrl+B)" :disabled="disabled" @mousedown.prevent @click="editor?.chain().focus().toggleBold().run()"><strong>B</strong></button>
    <button class="icon-button" :class="{ active: editor?.isActive('italic') }" :aria-pressed="!!editor?.isActive('italic')" aria-label="斜体" title="斜体 (Ctrl+I)" :disabled="disabled" @mousedown.prevent @click="editor?.chain().focus().toggleItalic().run()"><em>I</em></button>
    <button class="icon-button" :class="{ active: editor?.isActive('heading', { level: 2 }) }" :aria-pressed="!!editor?.isActive('heading', { level: 2 })" aria-label="小标题" title="小标题" :disabled="disabled" @mousedown.prevent @click="editor?.chain().focus().toggleHeading({ level: 2 }).run()">H</button>
    <button class="icon-button" :class="{ active: editor?.isActive('bulletList') }" :aria-pressed="!!editor?.isActive('bulletList')" aria-label="项目列表" title="项目列表" :disabled="disabled" @mousedown.prevent @click="editor?.chain().focus().toggleBulletList().run()"><AppIcon name="list" :size="17" /></button>
    <button class="icon-button" :class="{ active: editor?.isActive('taskList') }" :aria-pressed="!!editor?.isActive('taskList')" aria-label="待办清单" title="待办清单" :disabled="disabled" @mousedown.prevent @click="editor?.chain().focus().toggleTaskList().run()"><AppIcon name="checkbox" :size="17" /></button>
    <button class="icon-button" :class="{ active: editor?.isActive('link') }" aria-label="编辑链接" title="编辑链接" :disabled="disabled" @mousedown.prevent @click="editLink"><AppIcon name="link" :size="17" /></button>
  </div>
  <form v-if="linkOpen" class="memo-link-form" @submit.prevent="setLink">
    <input ref="linkInput" v-model="linkValue" type="text" inputmode="url" aria-label="链接地址" placeholder="链接地址" @keydown.esc.stop="linkOpen = false" />
    <button class="memo-open-button" :disabled="disabled" type="submit">{{ linkValue.trim() ? '应用' : '移除链接' }}</button>
    <button class="memo-open-button" type="button" @click="linkOpen = false">取消</button>
  </form>
  <div class="memo-editor-scroll"><EditorContent :editor="editor" /></div>
</template>
