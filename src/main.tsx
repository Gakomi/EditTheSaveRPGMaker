import { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  CheckCircle2,
  CircleAlert,
  File,
  FolderOpen,
  History,
  Languages,
  LoaderCircle,
  Moon,
  Save,
  ShieldCheck,
  Sun,
  Upload,
  X,
} from 'lucide-react'
import {
  basename,
  backups,
  choose,
  desktop,
  discard,
  extensions,
  formats,
  listenDrop,
  read,
  restore,
  sync,
  write,
  type Backup,
  type Document,
} from './files'
import { Chest, Gem, landscape, Logo } from './art'
import { Editor, type Tab } from './editor'
import { consent, useTranslations } from './translation'
import './style.css'

function Landing({ pick, dragging, busy }: { pick: () => void; dragging: boolean; busy: boolean }) {
  return (
    <main className="landing">
      <button className={`drop ${dragging ? 'over' : ''}`} onClick={pick} disabled={busy}>
        {landscape}
        <Chest />
        <strong>
          {busy ? 'Opening save…' : dragging ? 'Release to open' : 'Drop your save file here'}
        </strong>
        <span className="hint">or select a file from your computer</span>
        <span className="button primary">
          <FolderOpen />
          Browse Files
        </span>
      </button>
      <section className="formats">
        <h2>Supported formats</h2>
        <div className="format-grid">
          {Object.values(formats).map(([name, ext, hue]) => (
            <div className="format" key={ext}>
              <Gem hue={hue} />
              <div>
                RPG Maker {name}
                <code>.{ext}</code>
              </div>
            </div>
          ))}
        </div>
      </section>
      <p className="safety">
        <ShieldCheck />{' '}
        {desktop
          ? 'Your original file is backed up as a .bak file before every save.'
          : 'Files stay on your device. Changes are downloaded as a separate copy.'}
      </p>
    </main>
  )
}

function BackupList({
  files,
  path,
  busy,
  close,
  select,
}: {
  files: Backup[]
  path: string
  busy: boolean
  close: () => void
  select: (name: string) => void
}) {
  const modal = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    modal.current?.showModal()
  }, [])
  return (
    <dialog
      className="backups"
      ref={modal}
      aria-labelledby="restore-title"
      onCancel={(e) => {
        e.preventDefault()
        if (!busy) close()
      }}
    >
      <div className="dialogTitle">
        <h3 id="restore-title">Restore from Backup</h3>
        <button className="icon" aria-label="Close backups" onClick={close} disabled={busy}>
          <X />
        </button>
      </div>
      <code>{basename(path)}</code>
      {files.length ? (
        <>
          <p>The current file will be backed up before it is replaced.</p>
          <ul>
            {files.map((file) => (
              <li key={file.name}>
                <div>
                  <strong>{new Date(file.modified_ms).toLocaleString()}</strong>
                  <small>{file.size.toLocaleString()} bytes</small>
                  <code>{file.name}</code>
                </div>
                <button disabled={busy} onClick={() => select(file.name)}>
                  <History />
                  Restore
                </button>
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p>No backups found. Saving changes creates a .bak file next to this save.</p>
      )}
    </dialog>
  )
}

function App() {
  const [theme, setTheme] = useState(localStorage.getItem('theme') || 'dark')
  const [doc, setDoc] = useState<Document>()
  const [english,setEnglish]=useState(false)
  const {translations,loading,error:translationError}=useTranslations(doc,english)
  const [revision, reopen] = useState(0)
  const [path, setPath] = useState('')
  const [tab, setTab] = useState<Tab>('General & Gold')
  const [dirty, setDirty] = useState(false)
  const [drag, setDrag] = useState(false)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState<{ message: string; error?: boolean }>()
  const picker = useRef<HTMLInputElement>(null)
  const backupPicker = useRef<HTMLInputElement>(null)
  const [history, setHistory] = useState<Backup[]>()
  const form = useRef<HTMLFormElement>(null)
  const running = useRef(false)
  const unsaved = useRef(false)
  unsaved.current = dirty
  useEffect(() => {
    document.documentElement.dataset.theme = theme
    localStorage.setItem('theme', theme)
  }, [theme])
  async function run(task: () => Promise<void>) {
    if (running.current) return
    running.current = true
    setBusy(true)
    setNotice(undefined)
    try {
      await task()
    } catch (e) {
      setNotice({ error: true, message: String(e) })
    } finally {
      running.current = false
      setBusy(false)
    }
  }
  function show(opened: Document, source: string) {
    setDoc(opened)
    reopen((n) => n + 1)
    setPath(source)
    setTab('General & Gold')
    setDirty(false)
    setHistory(undefined)
    window.scrollTo(0, 0)
  }
  function load(file?: File | string) {
    if (document.querySelector('dialog[open]')) return
    void run(async () => {
      const source = file || (await choose())
      if (!source || (dirty && !(await discard()))) return
      const opened = await read(source)
      show(opened, typeof source === 'string' ? source : source.name)
    })
  }
  function listBackups() {
    if (!desktop) return backupPicker.current?.click()
    void run(async () => setHistory(await backups(path)))
  }
  function revert(source: string | File) {
    void run(async () => {
      if (dirty && !(await discard())) return
      setHistory(undefined)
      if (typeof source === 'string') {
        show(await restore(path, source), path)
        setNotice({ message: `Restored ${source}. The previous save was backed up.` })
      } else {
        // Browsers cannot enumerate siblings or replace the source on disk.
        const suffix = source.name.slice(path.length)
        if (!source.name.startsWith(path) || !/^(\.\d+)?\.bak$/.test(suffix))
          throw Error(`Choose a .bak file for ${path}.`)
        const copy = await read(new window.File([source], path))
        if (copy.engine !== doc?.engine || copy.encoding !== doc.encoding)
          throw Error('Backup format differs from the open save.')
        show(copy, path)
        setDirty(true)
        setNotice({ message: 'Backup loaded. Save Changes downloads a restored copy.' })
      }
    })
  }
  function pick() {
    if (desktop) load()
    else picker.current?.click()
  }
  function save() {
    if (!doc || !dirty || !form.current?.reportValidity()) return
    void run(async () => {
      const ready = tab === 'Raw Tree Inspector' ? await sync(doc, true) : doc
      const message = await write(path, ready)
      if (tab === 'Raw Tree Inspector') reopen((n) => n + 1)
      setDirty(false)
      setNotice({ message })
    })
  }
  function navigate(next: Tab) {
    if (!doc || tab === next || !form.current?.reportValidity()) return
    void run(async () => {
      if (tab === 'Raw Tree Inspector' || next === 'Raw Tree Inspector') {
        setDoc(await sync(doc, tab === 'Raw Tree Inspector'))
      }
      setTab(next)
    })
  }
  function close() {
    void run(async () => {
      if (dirty && !(await discard())) return
      setDoc(undefined)
      setDirty(false)
      setPath('')
    })
  }
  const actions = useRef({ load, pick, save })
  actions.current = { load, pick, save }
  useEffect(() => listenDrop(setDrag, (file) => actions.current.load(file)), [])
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.repeat || document.querySelector('dialog[open]'))
        return
      const k = e.key.toLowerCase()
      if (k === 'o' || k === 's') {
        e.preventDefault()
        if (!running.current) k === 'o' ? actions.current.pick() : actions.current.save()
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])
  useEffect(() => {
    if (!desktop) {
      const warn = (e: BeforeUnloadEvent) => {
        if (unsaved.current) e.preventDefault()
      }
      window.addEventListener('beforeunload', warn)
      return () => window.removeEventListener('beforeunload', warn)
    }
    const cleanup = getCurrentWindow().onCloseRequested(async (e) => {
      if (!unsaved.current && !running.current) return
      e.preventDefault()
      if (!running.current)
        void run(async () => {
          if (await discard()) await getCurrentWindow().destroy()
        })
    })
    return () => {
      void cleanup.then((stop) => stop())
    }
  }, [])
  const target = theme === 'dark' ? 'light' : 'dark'
  return (
    <>
      <header>
        <div className="bar">
          <div className="brand">
            <Logo />
            <h1>Save Editor</h1>
            <span>RPG Maker</span>
          </div>
          {doc && <span className="badge">RPG Maker {formats[doc.engine][0]}</span>}
          <div className="actions">
            <button onClick={pick} disabled={busy} title="Open File (Ctrl+O)">
              <FolderOpen />
              Open File
            </button>
            <button
              onClick={save}
              className="primary"
              disabled={!dirty || busy}
              title="Save Changes (Ctrl+S)"
            >
              <Save />
              Save Changes
            </button>
            <span className="sep" />
            <button
              className="translate"
              aria-label="Translate to English"
              aria-pressed={english}
              aria-busy={loading}
              disabled={busy}
              title={english?'Show original labels':'Translate to English'}
              onClick={()=>{if(english)setEnglish(false);else void run(async()=>setEnglish(await consent()))}}
            >
              {loading?<LoaderCircle className="spin"/>:<Languages/>}
              <span>{loading?'Translating…':english?'English labels':'Translate to English'}</span>
            </button>
            <button
              className="icon"
              aria-label={`Switch to ${target} mode`}
              title={`Switch to ${target} mode`}
              onClick={() => setTheme(target)}
            >
              {target === 'light' ? <Sun /> : <Moon />}
            </button>
          </div>
        </div>
      </header>
      <input
        ref={picker}
        type="file"
        hidden
        accept={extensions.map((ext) => '.' + ext).join(',')}
        onChange={(e) => {
          const f = e.target.files?.[0]
          if (f) load(f)
          e.target.value = ''
        }}
      />
      {!desktop && (
        <input
          hidden
          ref={backupPicker}
          type="file"
          accept=".bak"
          onChange={(e) => {
            const file = e.target.files?.[0]
            if (file) revert(file)
            e.target.value = ''
          }}
        />
      )}
      {history && (
        <BackupList
          path={path}
          files={history}
          busy={busy}
          close={() => setHistory(undefined)}
          select={revert}
        />
      )}
      {notice && (
        <div className={`notice ${notice.error ? 'error' : ''}`} role="alert">
          {notice.error ? <CircleAlert /> : <CheckCircle2 />}
          <span>{notice.message}</span>
          <button className="icon" aria-label="Dismiss" onClick={() => setNotice(undefined)}>
            <X />
          </button>
        </div>
      )}
      {!doc ? (
        <Landing pick={pick} dragging={drag} busy={busy} />
      ) : (
        <main className="workspace">
          {english&&translationError&&<p role="status" className="note translation-status">{translationError} Toggle translation off and on to retry.</p>}
          <div className="filename">
            <File />
            <h2 title={path}>{basename(path)}</h2>
            {dirty && <span>Unsaved changes</span>}
            <button onClick={listBackups} disabled={busy}>
              <History />
              Restore from Backup
            </button>
            <button className="icon" onClick={close} disabled={busy} aria-label="Close file">
              <X />
            </button>
          </div>
          <form ref={form} onSubmit={(e) => e.preventDefault()}>
            <fieldset disabled={busy}>
              <Editor
                key={revision}
                doc={doc}
                translations={translations}
                tab={tab}
                navigate={navigate}
                change={(next) => {
                  setDoc(next)
                  setDirty(true)
                  setNotice(undefined)
                }}
              />
            </fieldset>
          </form>
          {drag && (
            <div className="overlay">
              <Upload />
              Drop to open another file
            </div>
          )}
        </main>
      )}
    </>
  )
}

createRoot(document.getElementById('root')!).render(<App />)
