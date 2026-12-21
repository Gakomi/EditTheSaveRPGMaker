import { invoke, isTauri } from '@tauri-apps/api/core'
import { confirm, open } from '@tauri-apps/plugin-dialog'
import { getCurrentWebview } from '@tauri-apps/api/webview'

export const formats = {
  MZ: ['MZ', 'rmmzsave', 158],
  MV: ['MV', 'rpgsave', 209],
  VXAce: ['VX Ace', 'rvdata2', 266],
  VX: ['VX', 'rvdata', 37],
  XP: ['XP', 'rxdata', 350],
  Rpg2000_2003: ['2000 / 2003', 'lsd', 183],
} as const
export type Json = null | string | number | boolean | Json[] | { [key: string]: Json }
export type Group = 'items' | 'weapons' | 'armors' | 'switches' | 'variables'
type Table<T> = Record<string, T>
export interface Document {
  engine: keyof typeof formats
  encoding: string
  metadata: { gold: number; steps: number; playtime_frames: number }
  actors: ({ id: number; name: string } & Record<
    'level' | 'exp' | 'hp' | 'mp' | 'attack' | 'defense' | 'agility' | 'luck',
    number
  >)[]
  inventory: Record<'items' | 'weapons' | 'armors', Table<number>>
  switches: Table<boolean>
  variables: Table<number | string>
  names: Record<Group | 'actors' | 'item_descriptions', Table<string>>
  raw: Json
}
export const desktop = isTauri()
export const extensions = Object.values(formats).map((f) => f[1])
export const basename = (path: string) => path.split(/[/\\]/).pop()!
export const choose = () =>
  open({
    multiple: false,
    directory: false,
    filters: [
      { name: 'All RPG Maker saves', extensions },
      ...Object.values(formats).map(([engine, ext]) => ({
        name: `RPG Maker ${engine} (*.${ext})`,
        extensions: [ext],
      })),
      // The native dialog adds "*." to each extension.
      { name: 'All files (*.*)', extensions: ['*'] },
    ],
  })
export function discard() {
  const prompt = 'Discard your unsaved changes?'
  return desktop
    ? confirm(prompt, {
        title: 'Save Editor',
        kind: 'warning',
        okLabel: 'Discard',
        cancelLabel: 'Keep editing',
      })
    : window.confirm(prompt)
}

export interface Backup {
  name: string
  modified_ms: number
  size: number
}
export const backups = (path: string) => invoke<Backup[]>('list_backups', { path })
export const restore = (path: string, name: string) => invoke<Document>('restore_backup', { path, name })

async function browser() {
  const core = await import('./browser/core')
  await core.default()
  return core
}
export async function read(source: File | string): Promise<Document> {
  if (typeof source === 'string') return invoke('open_save', { path: source })
  const core = await browser()
  return JSON.parse(core.parse(source.name, new Uint8Array(await source.arrayBuffer())))
}
export async function sync(doc: Document, fromRaw: boolean): Promise<Document> {
  if (desktop) return invoke('sync_document', { doc, fromRaw })
  return JSON.parse((await browser()).sync(JSON.stringify(doc), fromRaw))
}
export async function write(path: string, doc: Document) {
  if (desktop) {
    const backup = await invoke<string>('save_file', { path, doc })
    return `Changes saved. Backup: ${basename(backup)}`
  }
  const bytes = (await browser()).encode(JSON.stringify(doc))
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob([new Uint8Array(bytes)]))
  link.download = basename(path)
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 30000)
  return 'Edited copy downloaded. Your original file is unchanged.'
}
export function listenDrop(highlight: (on: boolean) => void, load: (source: string | File) => void) {
  if (desktop) {
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      highlight(payload.type === 'enter' || payload.type === 'over')
      if (payload.type === 'drop' && payload.paths.length) load(payload.paths[0])
    })
    return () => {
      void unlisten.then((stop) => stop())
    }
  }
  function drag(e: DragEvent) {
    e.preventDefault()
    if (e.type === 'dragleave' && e.relatedTarget) return
    highlight(e.type === 'dragover')
    if (e.type === 'drop' && e.dataTransfer?.files[0]) load(e.dataTransfer.files[0])
  }
  const events = ['dragover', 'dragleave', 'drop'] as const
  events.forEach((event) => window.addEventListener(event, drag))
  return () => events.forEach((event) => window.removeEventListener(event, drag))
}
