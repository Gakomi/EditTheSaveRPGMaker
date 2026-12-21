import { useEffect, useMemo, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { confirm } from '@tauri-apps/plugin-dialog'
import { desktop, type Document } from './files'

export type Translations = ReadonlyMap<string,string>
const empty: Translations = new Map()
const prompt = 'Translate labels to English for this session? Uncached non-English labels, including actor names and item descriptions, will be sent to Google Translate and cached on this device. Save files and variable values stay local.'

export async function consent(){
  return desktop ? confirm(prompt,{title:'Translate to English',okLabel:'Translate',cancelLabel:'Cancel'}) : window.confirm(prompt)
}

// Keep this allowlist independent of both editable values and raw fields.
function labelsFor(names:Document['names'], actorNames:string[]){
  const labels=new Set(actorNames)
  for(const group of [names.actors,names.items,names.item_descriptions,names.weapons,names.armors,names.switches,names.variables]){
    for(const text of Object.values(group??{}))labels.add(text)
  }
  return [...labels].filter(text=>/[^\x00-\x7f]/u.test(text)&&[...text].some(c=>c.charCodeAt(0)>127&&/\p{L}/u.test(c)))
}

// The standalone browser preview has no Tauri commands or filesystem. It can
// only see actor names; use origin-local storage for those translations.
async function preview(labels:string[],signal:AbortSignal){
  const key='translation_cache'
  const cache=new Map<string,string>(JSON.parse(localStorage.getItem(key)??'[]'))
  const missing=labels.filter(s=>!cache.has(s)&&s.length<=4500)
  while(missing.length){
    const body=new URLSearchParams()
    const batch:string[]=[]
    let length=0
    while(missing.length&&batch.length<100&&length+missing[0].length<=4500){
      const label=missing.shift()!
      length+=label.length
      batch.push(label)
      body.append('q',label)
    }
    try {
      const res=await fetch('https://translate.googleapis.com/translate_a/t?client=gtx&sl=auto&tl=en',
        {method:'POST',body,signal,credentials:'omit',referrerPolicy:'no-referrer'})
      if(!res.ok)break
      const rows=await res.json()
      if(!Array.isArray(rows)||rows.length!==batch.length||!rows.every(r=>Array.isArray(r)&&typeof r[0]==='string'))break
      batch.forEach((s,i)=>cache.set(s,rows[i][0]))
    }catch{break}
    localStorage.setItem(key,JSON.stringify([...cache]))
    if(missing.length)await new Promise(resolve=>setTimeout(resolve,150))
  }
  return new Map(labels.filter(s=>cache.has(s)).map(s=>[s,cache.get(s)!]))
}

export function useTranslations(doc:Document|undefined,enabled:boolean){
  const names=doc?.names
  // Stat edits replace the actors array, but must not start new translation jobs.
  const actorNames=JSON.stringify(doc?.actors.map(a=>a.name)??[])
  const labels=useMemo(()=>names?labelsFor(names,JSON.parse(actorNames)):[],[names,actorNames])
  const [pairs,setPairs]=useState<Translations>(empty)
  const [loading,setLoading]=useState(false)
  const [error,setError]=useState('')
  useEffect(()=>{
    setError('')
    setLoading(false)
    if(!enabled || !labels.length) {
      setPairs(empty)
      return
    }
    const controller=new AbortController()
    setLoading(true)
    const job=desktop
      ? invoke<Record<string,string>>('translate_labels',{labels}).then(data=>new Map(Object.entries(data)))
      : preview(labels,controller.signal)
    job.then(data=>{
      if(controller.signal.aborted)return
      setPairs(data)
      if(data.size<labels.length)setError('Some translations are unavailable. Showing original labels where needed.')
    }).catch(e=>{
      if(!controller.signal.aborted)setError(String(e))
    }).finally(()=>{
      if(!controller.signal.aborted)setLoading(false)
    })
    return ()=>controller.abort()
  },[enabled,labels])
  return {translations:enabled?pairs:empty,loading,error}
}
