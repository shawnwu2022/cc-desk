<script lang="ts">
let nextId = 0
</script>
<script setup lang="ts">
import { computed, ref } from 'vue'

defineOptions({ inheritAttrs: false })
const props = withDefaults(defineProps<{
  modelValue: string
  label?: string
  id?: string
  type?: string
  size?: 'compact' | 'normal' | 'primary'
  invalid?: boolean
  describedBy?: string
  disabled?: boolean
  readonly?: boolean
}>(), { type: 'text', size: 'normal', invalid: false, disabled: false, readonly: false })
const emit = defineEmits<{ 'update:modelValue': [value: string] }>()
const generatedId = `ui-input-${++nextId}`
const inputId = computed(() => props.id ?? generatedId)
const compositionDraft = ref<string | null>(null)
function onCompositionStart(event: Event) {
  compositionDraft.value = (event.target as HTMLInputElement).value
}
function onInput(event: InputEvent) {
  const value = (event.target as HTMLInputElement).value
  if (event.isComposing || compositionDraft.value !== null) compositionDraft.value = value
  else emit('update:modelValue', value)
}
function finishComposition(event: Event) {
  if (compositionDraft.value === null) return
  compositionDraft.value = null
  emit('update:modelValue', (event.target as HTMLInputElement).value)
}
</script>

<template>
  <div class="ui-field">
    <label v-if="label" :for="inputId" class="ui-field-label">{{ label }}</label>
    <input v-bind="$attrs" :id="inputId" class="ui-input" :class="`ui-control--${size}`" :type="type"
      :value="compositionDraft ?? modelValue" :disabled="disabled" :readonly="readonly" :aria-invalid="invalid || undefined"
      :aria-describedby="describedBy ?? $attrs['aria-describedby'] as string | undefined"
      @compositionstart="onCompositionStart" @compositionend="finishComposition" @change="finishComposition" @input="onInput" />
  </div>
</template>
