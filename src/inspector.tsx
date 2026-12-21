import { useEffect, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { ChevronDown, ChevronRight, Pencil, Search, X } from 'lucide-react'
import type { Json } from './files'

type Row = { path: string[]; value: Json }
function replace(root: Json, path: string[], value: Json): Json {
  if (!path.length) return value
  const [head, ...tail] = path
  if (Array.isArray(root)) {
    const copy = root.slice()
    copy[+head] = replace(copy[+head], tail, value)
    return copy
  }
  if (root && typeof root === 'object') return { ...root, [head]: replace(root[head], tail, value) }
  throw Error('Invalid tree path')
}
function Edit({ row, apply, close }: { row: Row; apply: (v: Json) => void; close: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [error, setError] = useState('')
  const [text, setText] = useState(() => JSON.stringify(row.value, null, 2))
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  return createPortal(
    <dialog ref={dialog} onCancel={close}>
      <div className="dialogTitle">
        <h3>Edit JSON value</h3>
        <button className="icon" aria-label="Close" onClick={close}>
          <X />
        </button>
      </div>
      <code>{row.path.join(' / ') || 'Root'}</code>
      <textarea
        aria-label="JSON value"
        spellCheck={false}
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      {error && <p role="alert">{error}</p>}
      <div className="actions">
        <button onClick={close}>Cancel</button>
        <button
          className="primary"
          onClick={() => {
            try {
              const value = JSON.parse(text)
              if (!row.path.length && (!value || typeof value !== 'object' || Array.isArray(value)))
                throw Error('Root must be an object.')
              apply(value)
            } catch (e) {
              setError(String(e))
            }
          }}
        >
          Apply
        </button>
      </div>
    </dialog>,
    document.body,
  )
}

function summary(v: Json) {
  if (Array.isArray(v)) return `[${v.length}]`
  if (v && typeof v === 'object') return `{${Object.keys(v).length}}`
  if (typeof v === 'string' && v.length > 100) return JSON.stringify(v.slice(0, 100) + '…')
  return JSON.stringify(v)
}

export function Inspector({ value, set }: { value: Json; set: (v: Json) => void }) {
  const [original] = useState(() => value)
  const [query, filter] = useState('')
  const [expanded, expand] = useState(new Set(['[]']))
  const [limit, more] = useState(150)
  const [edit, select] = useState<Row>()
  const search = query.trim().toLowerCase()
  const rows = useMemo(() => {
    const result: Row[] = []
    function walk(v: Json, path: string[]) {
      const branch = !!v && typeof v === 'object'
      if (
        !search ||
        path.at(-1)?.toLowerCase().includes(search) ||
        (!branch && String(v).toLowerCase().includes(search))
      ) {
        result.push({ path, value: v })
      }
      if (branch && (search || expanded.has(JSON.stringify(path)))) {
        for (const [key, child] of Object.entries(v)) {
          if (result.length > limit) break
          walk(child, [...path, key])
        }
      }
    }
    walk(value, [])
    return result
  }, [value, search, expanded, limit])
  function toggle(path: string[]) {
    const next = new Set(expanded)
    if (search) {
      for (let i = 0; i < path.length; i++) next.add(JSON.stringify(path.slice(0, i)))
      filter('')
    }
    const key = JSON.stringify(path)
    if (!search && next.has(key)) next.delete(key)
    else next.add(key)
    expand(next)
  }
  return (
    <div className="panel tree">
      <div className="tableTools">
        <label className="search">
          <Search />
          <input
            type="search"
            aria-label="Search tree"
            value={query}
            placeholder="Search keys or values"
            onChange={(e) => {
              filter(e.target.value)
              more(150)
            }}
          />
        </label>
        {value !== original && (
          <button type="button" onClick={() => set(original)}>
            Reset raw edits
          </button>
        )}
        <button
          type="button"
          onClick={() => {
            expand(new Set(['[]']))
            filter('')
            more(150)
          }}
        >
          Collapse all
        </button>
      </div>
      {!rows.length && <p className="empty">No matching fields.</p>}
      {rows.slice(0, limit).map((row) => {
        const { path, value: v } = row
        const branch = !!v && typeof v === 'object'
        const key = JSON.stringify(path)
        const open = !search && expanded.has(key)
        const label = (search ? path.join(' / ') : path.at(-1)) ?? 'Root'
        return (
          <div
            className="node"
            key={key}
            style={{ paddingLeft: search ? 14 : 14 + Math.min(path.length, 12) * 17 }}
          >
            <button
              type="button"
              title={path.join(' / ')}
              aria-expanded={branch ? open : undefined}
              onClick={() => (branch ? toggle(path) : select(row))}
            >
              {branch ? open ? <ChevronDown /> : <ChevronRight /> : <i />}
              <b>{label}</b>
              <span>{summary(v)}</span>
            </button>
            <button type="button" className="icon" aria-label={`Edit ${label}`} onClick={() => select(row)}>
              <Pencil />
            </button>
          </div>
        )
      })}
      {rows.length > limit && (
        <button type="button" className="more" onClick={() => more(limit + 150)}>
          Show more fields
        </button>
      )}
      {edit && (
        <Edit
          row={edit}
          close={() => select(undefined)}
          apply={(v) => {
            set(replace(value, edit.path, v))
            select(undefined)
          }}
        />
      )}
    </div>
  )
}
