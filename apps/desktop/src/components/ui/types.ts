import type { Component } from 'vue'

export interface SegmentedOption {
  value: string
  label: string
  disabled?: boolean
}

export interface ContextMenuItemDef {
  key: string
  label: string
  icon?: Component
  shortcut?: string
  danger?: boolean
  disabled?: boolean
  separatorBefore?: boolean
}