import { useState } from 'react'
import {
  Backpack,
  Braces,
  ChevronLeft,
  ChevronRight,
  Clock3,
  Coins,
  Footprints,
  Search,
  SlidersHorizontal,
  ToggleLeft,
  Users,
} from 'lucide-react'
import { type Document, type Group } from './files'
import { Inspector } from './inspector'
import type { Translations } from './translation'

const tabs = {
  'General & Gold': SlidersHorizontal,
  'Party Stats': Users,
  Inventory: Backpack,
  'Switches & Variables': ToggleLeft,
  'Raw Tree Inspector': Braces,
}
export type Tab = keyof typeof tabs
type Props = { doc: Document; change: (doc: Document) => void; translations:Translations }

function Label({source,translations}:{source:string,translations:Translations}){
  const english=translations.get(source)
  return english&&english!==source?<span className="translated" title={source}>{english}</span>:<>{source}</>
}

function Numeric({
  name,
  value,
  set,
  min,
  max,
  decimal = false,
}: {
  name: string
  value: number
  set: (n: number) => void
  min?: number
  max?: number
  decimal?: boolean
}) {
  return (
    <input
      type="number"
      aria-label={name}
      defaultValue={value}
      min={min ?? Number.MIN_SAFE_INTEGER}
      max={max ?? Number.MAX_SAFE_INTEGER}
      step={decimal ? 'any' : 1}
      required
      onChange={(e) => {
        if (e.target.validity.valid) set(e.target.valueAsNumber)
      }}
    />
  )
}

function General({ doc, change }: Props) {
  const { metadata: m } = doc
  const seconds = Math.floor(m.playtime_frames / 60)
  const playtime = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    .map((n) => String(n).padStart(2, '0'))
    .join(':')
  const edit = (key: keyof typeof m, n: number) => change({ ...doc, metadata: { ...m, [key]: n } })
  return (
    <div className="panel">
      <h3>General &amp; Gold</h3>
      <div className="fields general">
        <label>
          <span>
            <Coins />
            Gold
          </span>
          <Numeric name="Gold" value={m.gold} min={0} set={(n) => edit('gold', n)} />
        </label>
        <label>
          <span>
            <Footprints />
            Steps
          </span>
          <Numeric name="Steps" value={m.steps} min={0} set={(n) => edit('steps', n)} />
        </label>
        <label>
          <span>
            <Clock3 />
            Playtime <small>HH:MM:SS</small>
          </span>
          <input
            aria-label="Playtime"
            required
            defaultValue={playtime}
            pattern="[0-9]{1,8}:[0-5][0-9]:[0-5][0-9]"
            title="Hours:minutes:seconds"
            onChange={(e) => {
              if (!e.target.validity.valid) return
              const [h, mn, s] = e.target.value.split(':').map(Number)
              edit('playtime_frames', ((h * 60 + mn) * 60 + s) * 60 + (m.playtime_frames % 60))
            }}
          />
        </label>
      </div>
    </div>
  )
}

const stats = {
  level: 'Level',
  exp: 'EXP',
  hp: 'HP',
  mp: 'MP',
  attack: 'Attack',
  defense: 'Defense',
  agility: 'Agility',
  luck: 'Luck',
}
function Party({ doc, change,translations }: Props) {
  if (!doc.actors.length) return <p className="empty">No party members in this save.</p>
  return (
    <>
      {doc.actors.map((actor, i) => (
        <div className="panel" key={actor.id}>
          <h3>
            <Label source={actor.name || doc.names.actors?.[actor.id] || `Actor ${actor.id}`} translations={translations}/> <small>#{actor.id}</small>
          </h3>
          <div className="fields">
            {(Object.keys(stats) as (keyof typeof stats)[]).map((key) =>
              key === 'luck' && ['XP', 'VX', 'Rpg2000_2003'].includes(doc.engine) ? null : (
                <label key={key}>
                  {stats[key]}
                  <Numeric
                    name={stats[key]}
                    value={actor[key]}
                    set={(n) => {
                      const actors = doc.actors.slice()
                      actors[i] = { ...actor, [key]: n }
                      change({ ...doc, actors })
                    }}
                  />
                </label>
              ),
            )}
          </div>
        </div>
      ))}
      <p className="note">
        Attack, defense, agility and luck show the saved stat modifiers. Equipment and class bonuses are
        calculated in game.
      </p>
    </>
  )
}

export function Filter({
  value,
  set,
  placeholder,
}: {
  value: string
  set: (s: string) => void
  placeholder: string
}) {
  return (
    <label className="search">
      <Search />
      <input
        aria-label={placeholder}
        placeholder={placeholder}
        type="search"
        value={value}
        onChange={(e) => set(e.target.value)}
      />
    </label>
  )
}

const groups = {
  items: 'Items',
  weapons: 'Weapons',
  armors: 'Armors',
  switches: 'Switches',
  variables: 'Variables',
}
const pageSize = 50
function DataTable({ doc, change, inventory, translations }: Props & { inventory: boolean }) {
  const [group, select] = useState<Group>(inventory ? 'items' : 'switches')
  const [query, filter] = useState('')
  const [page, setPage] = useState(0)
  const [status, setStatus] = useState('All')
  const choices: Group[] = inventory
    ? doc.encoding === 'Lcf'
      ? ['items']
      : ['items', 'weapons', 'armors']
    : ['switches', 'variables']
  const values = group === 'switches' || group === 'variables' ? doc[group] : doc.inventory[group]
  const names = doc.names[group]
  const descriptions=group==='items'?doc.names.item_descriptions:undefined
  const search=query.trim().toLowerCase()
  const ids = Object.keys({ ...names, ...values }).filter((id) => {
    if (status === 'Owned' && !values[id]) return false
    if (status === 'ON' && !values[id]) return false
    if (status === 'OFF' && values[id]) return false
    if(!search)return true
    const description=descriptions?.[id]??''
    return [id,names[id],translations.get(names[id]),description,translations.get(description)]
      .some(text=>text?.toLowerCase().includes(search))
  })
  const current = Math.min(page, Math.max(0, Math.ceil(ids.length / pageSize) - 1))
  const start = current * pageSize
  const valid = () => document.querySelector('form')?.reportValidity()
  function update(id: string, value: boolean | string | number) {
    if (group === 'switches' || group === 'variables')
      change({ ...doc, [group]: { ...values, [id]: value } })
    else change({ ...doc, inventory: { ...doc.inventory, [group]: { ...values, [id]: value } } })
  }
  return (
    <div className="panel">
      <div className="tableTools">
        <div className="segment">
          {choices.map((g) => (
            <button
              type="button"
              aria-pressed={g === group}
              key={g}
              onClick={() => {
                if (!valid()) return
                select(g)
                filter('')
                setPage(0)
                setStatus('All')
              }}
            >
              {groups[g]}
            </button>
          ))}
        </div>
        <Filter
          value={query}
          set={(s) => {
            if (valid()) {
              filter(s)
              setPage(0)
            }
          }}
          placeholder="Search by ID or name"
        />
        {group !== 'variables' && (
          <select
            aria-label="Filter"
            value={status}
            onChange={(e) => {
              if (valid()) {
                setStatus(e.target.value)
                setPage(0)
              }
            }}
          >
            <option>All</option>
            {inventory ? (
              <option>Owned</option>
            ) : (
              <>
                <option>ON</option>
                <option>OFF</option>
              </>
            )}
          </select>
        )}
      </div>
      <table>
        <thead>
          <tr>
            <th>ID</th>
            <th>Name</th>
            <th>{inventory ? 'Quantity' : group === 'switches' ? 'State' : 'Value'}</th>
          </tr>
        </thead>
        <tbody>
          {ids.slice(start, start + pageSize).map((id) => {
            const source = names[id] || `${groups[group].slice(0, -(group === 'switches' ? 2 : 1))} ${id}`
            const label = translations.get(source) || source
            const description=descriptions?.[id]
            const value = values[id] ?? 0
            return (
              <tr key={group + id}>
                <td>{id}</td>
                <td>
                  <Label source={source} translations={translations}/>
                  {description&&<small className="description"><Label source={description} translations={translations}/></small>}
                </td>
                <td>
                  {group === 'switches' ? (
                    <button
                      className="toggle"
                      type="button"
                      role="switch"
                      aria-label={label}
                      aria-checked={!!value}
                      onClick={() => update(id, !value)}
                    >
                      <i />
                      {value ? 'ON' : 'OFF'}
                    </button>
                  ) : typeof value === 'string' ? (
                    <input aria-label={label} value={value} onChange={(e) => update(id, e.target.value)} />
                  ) : (
                    <Numeric
                      name={label}
                      value={Number(value)}
                      min={inventory ? 0 : undefined}
                      max={inventory && doc.encoding === 'Lcf' ? 255 : undefined}
                      decimal={!inventory && doc.encoding !== 'Lcf'}
                      set={(n) => update(id, n)}
                    />
                  )}
                </td>
              </tr>
            )
          })}
        </tbody>
      </table>
      {!ids.length && (
        <p className="empty">
          {query || status !== 'All'
            ? 'No matching entries.'
            : `No ${groups[group].toLowerCase()} in this save.`}
        </p>
      )}
      {!!ids.length && (
        <div className="pages">
          {start + 1}–{Math.min(start + pageSize, ids.length)} of {ids.length}
          <button
            type="button"
            className="icon"
            aria-label="Previous page"
            disabled={!current}
            onClick={() => valid() && setPage(current - 1)}
          >
            <ChevronLeft />
          </button>
          <button
            type="button"
            className="icon"
            aria-label="Next page"
            disabled={start + pageSize >= ids.length}
            onClick={() => valid() && setPage(current + 1)}
          >
            <ChevronRight />
          </button>
        </div>
      )}
    </div>
  )
}

export function Editor({ tab, navigate, ...props }: Props & { tab: Tab; navigate: (t: Tab) => void }) {
  const raw = props.doc.raw
  const binary =
    ['RubyMarshal', 'Lcf'].includes(props.doc.encoding) && raw && typeof raw === 'object' && 'fields' in raw
  return (
    <>
      <nav>
        {(Object.keys(tabs) as Tab[]).map((t) => {
          const Icon = tabs[t]
          return (
            <button
              type="button"
              key={t}
              aria-current={tab === t ? 'page' : undefined}
              onClick={() => navigate(t)}
            >
              <Icon />
              {t}
            </button>
          )
        })}
      </nav>
      {tab === 'General & Gold' ? (
        <General {...props} />
      ) : tab === 'Party Stats' ? (
        <Party {...props} />
      ) : tab === 'Raw Tree Inspector' ? (
        <>
          {binary && (
            <p className="note">
              {props.doc.encoding === 'Lcf'
                ? 'Chunk values are shown as byte arrays (0–255).'
                : 'Edit values in place. Ruby class names and object references are preserved.'}
            </p>
          )}
          <Inspector
            value={binary ? raw.fields : raw}
            set={(value) => props.change({ ...props.doc, raw: binary ? { ...raw, fields: value } : value })}
          />
        </>
      ) : (
        <DataTable {...props} key={tab} inventory={tab === 'Inventory'} />
      )}
    </>
  )
}
