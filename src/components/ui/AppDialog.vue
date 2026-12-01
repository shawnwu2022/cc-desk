<script lang="ts">
// Only the uppermost shared modal owns document focus when dialogs are nested.
const modalStack: HTMLElement[] = []
let nextId = 0
</script>
<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AppButton from './AppButton.vue'

defineOptions({ inheritAttrs: false })
const props = withDefaults(defineProps<{
  open?: boolean
  title: string
  description?: string
  showClose?: boolean
  variant?: 'dialog' | 'drawer'
}>(), { open: false, showClose: true, variant: 'dialog' })
const emit = defineEmits<{ 'update:open': [open: boolean]; close: [] }>()
const { t } = useI18n()
const panel = ref<HTMLElement | null>(null)
const titleId = `ui-dialog-title-${++nextId}`
const descriptionId = `${titleId}-description`
let opener: HTMLElement | null = null
let ownedPanel: HTMLElement | null = null
function isTop() { return modalStack[modalStack.length - 1] === ownedPanel }
function available(element: HTMLElement, hiddenStyles = new Map<HTMLElement, boolean>()): boolean {
  if (!element.isConnected || element.matches(':disabled, input[type="hidden"]')
    || element.closest('[hidden], [inert], [aria-hidden="true"]')) return false
  for (let ancestor: HTMLElement | null = element; ancestor; ancestor = ancestor.parentElement) {
    // Closed details hide their contents without changing computed display.
    // Only the first summary (and its children) remains keyboard-accessible.
    if (ancestor instanceof HTMLDetailsElement && !ancestor.open && ancestor !== element) {
      const summary = [...ancestor.children].find(child => child.tagName === 'SUMMARY')
      if (!summary?.contains(element)) return false
    }
    let hidden = hiddenStyles.get(ancestor)
    if (hidden === undefined) {
      const style = getComputedStyle(ancestor)
      hidden = style.display === 'none' || style.visibility === 'hidden' || style.visibility === 'collapse'
      hiddenStyles.set(ancestor, hidden)
    }
    if (hidden) return false
  }
  return true
}
function focusable() {
  // 同一次焦点扫描共享祖先样式；下次扫描重新读取动态可见性。
  const hiddenStyles = new Map<HTMLElement, boolean>()
  return [...(panel.value?.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], details > summary:first-of-type, [tabindex]') ?? [])]
    .filter(element => !element.matches('[tabindex="-1"]') && available(element, hiddenStyles))
}
function danger(element: HTMLElement) { return !!element.closest('[data-danger="true"], .ui-button--danger') }
function initialFocus() {
  const controls = focusable()
  controls.filter(danger).forEach((element) => element.removeAttribute('autofocus'))
  const safe = controls.filter((element) => !danger(element))
  ;(safe.find((element) => element.hasAttribute('autofocus')) ?? safe[0] ?? panel.value)?.focus()
}
function close() {
  emit('update:open', false)
  emit('close')
}
function onKeydown(event: KeyboardEvent) {
  if (!isTop()) return
  if (event.key === 'Escape') {
    if (event.isComposing || event.keyCode === 229) return
    event.preventDefault(); event.stopPropagation(); close(); return
  }
  if (event.key !== 'Tab') return
  const controls = focusable()
  const first = controls[0]; const last = controls[controls.length - 1]
  if (!first) { event.preventDefault(); panel.value?.focus(); return }
  if (event.shiftKey && (document.activeElement === first || document.activeElement === panel.value)) {
    event.preventDefault(); last.focus()
  } else if (!event.shiftKey && (document.activeElement === last || document.activeElement === panel.value)) {
    event.preventDefault(); first.focus()
  }
}
function onFocusIn(event: FocusEvent) {
  if (props.open && isTop() && event.target instanceof Node && !panel.value?.contains(event.target)) initialFocus()
}
function releaseFocus() {
  const wasTop = isTop()
  const focusAtRelease = document.activeElement
  const target = opener
  const index = ownedPanel ? modalStack.indexOf(ownedPanel) : -1
  if (index >= 0) modalStack.splice(index, 1)
  ownedPanel = null
  document.removeEventListener('focusin', onFocusIn)
  const remainingOwner = modalStack[modalStack.length - 1]
  // Parent navigation can hide the opener later in this same render. Wait for
  // that DOM commit, and never steal focus from a newer modal or destination.
  if (wasTop) void nextTick(() => {
    if (modalStack[modalStack.length - 1] !== remainingOwner) return
    if (document.activeElement !== document.body && document.activeElement !== focusAtRelease) return
    if (target && available(target)) target.focus()
  })
}
watch(() => props.open, async (open) => {
  if (!open) { releaseFocus(); return }
  opener = document.activeElement instanceof HTMLElement ? document.activeElement : null
  await nextTick()
  if (!props.open || !panel.value) return
  ownedPanel = panel.value
  modalStack.push(ownedPanel)
  document.addEventListener('focusin', onFocusIn)
  initialFocus()
}, { immediate: true, flush: 'post' })
onBeforeUnmount(releaseFocus)
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="ui-modal-backdrop" :class="{ 'ui-modal-backdrop--drawer': variant === 'drawer' }">
      <section v-bind="$attrs" ref="panel" class="ui-dialog" :class="{ 'ui-drawer': variant === 'drawer' }" role="dialog"
        aria-modal="true" :aria-labelledby="titleId" :aria-describedby="description ? descriptionId : undefined" tabindex="-1" @keydown="onKeydown">
        <header class="ui-dialog-header">
          <h2 :id="titleId">{{ title }}</h2>
          <div v-if="$slots.headerActions" class="ui-dialog-header-actions"><slot name="headerActions" /></div>
          <AppButton v-if="showClose" variant="ghost" size="compact" class="ui-icon-button" :aria-label="t('close')" @click="close"><span aria-hidden="true">×</span></AppButton>
        </header>
        <div class="ui-dialog-body">
          <p v-if="description" :id="descriptionId" class="ui-description">{{ description }}</p>
          <slot />
        </div>
        <footer v-if="$slots.footer" class="ui-dialog-footer"><slot name="footer" /></footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.ui-dialog-header-actions { display: flex; align-items: center; gap: 8px; margin-left: auto; }
</style>
