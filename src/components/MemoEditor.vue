<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import DOMPurify from 'dompurify'
import { EditorContent, useEditor } from '@tiptap/vue-3'
import { getMarkRange, type Range } from '@tiptap/core'
import StarterKit from '@tiptap/starter-kit'
import TaskList from '@tiptap/extension-task-list'
import TaskItem from '@tiptap/extension-task-item'
import AppIcon from './AppIcon.vue'
import { errorText, invoke, isDesktop } from '../desktop/bridge'
import { memoWebUrl } from '../utils/memoLinks'

const props = defineProps<{ html: string; disabled: boolean }>()
const emit = defineEmits<{ change: [html: string, text: string] }>()
const linkTarget = ref<{ range: Range; href: string }>()
const linkValue = ref('')
const linkError = ref('')
const linkInput = ref<HTMLInputElement>()
const editor = useEditor({
  extensions: [StarterKit.configure({ heading: { levels: [2, 3] }, link: { openOnClick: false, defaultProtocol: 'https' } }), TaskList, TaskItem],
  content: DOMPurify.sanitize(props.html, { USE_PROFILES: { html: true } }),
  editable: !props.disabled,
  editorProps: { attributes: { 'aria-label': '备忘录正文', role: 'textbox', 'aria-multiline': 'true' } },
  onUpdate({ editor: current }) {
    if (linkTarget.value) closeLink()
    emit('change', current.getHTML(), current.getText().replace(/\s+/gu, ' ').trim())
  },
})
watch(() => props.disabled, disabled => editor.value?.setEditable(!disabled, false))

function linkAtAnchor(anchor: HTMLAnchorElement) {
  const current = editor.value
  if (!current) return
  const href = anchor.getAttribute('href') ?? ''
  const from = current.view.posAtDOM(anchor, 0)
  const mark = current.schema.marks.link
  const range = mark && getMarkRange(current.state.doc.resolve(from), mark, { href })
  return { range: range || { from, to: current.view.posAtDOM(anchor, anchor.childNodes.length) }, href }
}

async function showLinkForm(range: Range, href = '') {
  linkTarget.value = { range, href }
  linkValue.value = href
  linkError.value = ''
  await nextTick()
  linkInput.value?.focus({ preventScroll: true })
  linkInput.value?.select()
}

function editLink() {
  const current = editor.value
  if (!current || props.disabled) return
  const { from, to, empty, $from } = current.state.selection
  const link = current.schema.marks.link
  const range = link && getMarkRange($from, link)
  const inside = range && (empty ? range.from < from && from < range.to : range.from <= from && range.to >= to)
  const href = inside ? current.getAttributes('link').href ?? '' : ''
  void showLinkForm(empty && inside && range ? range : { from, to }, href)
}

function closeLink() {
  linkTarget.value = undefined
  linkError.value = ''
}

function cancelLink() {
  closeLink()
  editor.value?.commands.focus(undefined, { scrollIntoView: false })
}

function setLink() {
  const current = editor.value
  const target = linkTarget.value
  if (!current || !target || props.disabled) return
  const { range } = target
  const label = linkValue.value.trim()
  if (!label) {
    if (target.href) current.chain().focus().setTextSelection(range).unsetLink().run()
    closeLink()
    return
  }

  const href = memoWebUrl(label)
  if (!href) { linkError.value = '请输入有效的 HTTP 或 HTTPS 网页链接。'; return }

  const chain = current.chain().focus()
  const success = range.from === range.to
    ? chain.insertContentAt(range, { type: 'text', text: label, marks: [{ type: 'link', attrs: { href } }] })
        .unsetMark('link').setMeta('preventAutolink', true).run()
    : chain.setTextSelection(range).setLink({ href }).run()
  if (success) closeLink()
  else linkError.value = '无法添加链接，请检查选中的内容。'
}

function findAnchor(event: MouseEvent) {
  const anchor = event.target instanceof Element ? event.target.closest<HTMLAnchorElement>('a[href]') : null
  return anchor && editor.value?.view.dom.contains(anchor) ? anchor : null
}

async function openLink(rawHref: string) {
  const href = memoWebUrl(rawHref)
  if (!href) { linkError.value = '这个链接不是有效的 HTTP 或 HTTPS 网页地址。'; return }
  linkError.value = ''
  try {
    if (isDesktop) await invoke('open_mail_link', { url: href })
    else window.open(href, '_blank', 'noopener,noreferrer')
  } catch (error) { linkError.value = errorText(error) }
}

function handleLinkClick(event: MouseEvent) {
  const anchor = findAnchor(event)
  if (!anchor || event.button !== 0) return
  event.preventDefault()
  if (event.ctrlKey) { void openLink(anchor.getAttribute('href') ?? ''); return }
  if (props.disabled || window.getSelection()?.type === 'Range') return
  const link = linkAtAnchor(anchor)
  if (link) void showLinkForm(link.range, link.href)
}

function blockAuxiliaryNavigation(event: MouseEvent) {
  if (findAnchor(event)) event.preventDefault()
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
  <form v-if="linkTarget" class="memo-link-form" @submit.prevent="setLink">
    <input ref="linkInput" v-model="linkValue" type="text" inputmode="url" aria-label="链接地址" placeholder="链接地址"
      :aria-invalid="!!linkError" @input="linkError = ''" @keydown.esc.stop.prevent="cancelLink" />
    <button class="memo-open-button" :disabled="disabled || (!linkValue.trim() && !linkTarget.href)" type="submit">{{ !linkValue.trim() && linkTarget.href ? '移除链接' : '应用' }}</button>
    <button class="memo-open-button" type="button" @click="cancelLink">取消</button>
  </form>
  <p v-if="linkError" class="memo-link-error" role="alert">{{ linkError }}</p>
  <div class="memo-editor-scroll" @click="handleLinkClick" @auxclick="blockAuxiliaryNavigation"><EditorContent :editor="editor" /></div>
</template>
