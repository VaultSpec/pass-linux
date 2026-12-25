/** The approval popup's window: what to ask comes from the app, the answer goes back to it. */
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { mountApproval } from '../pass-fe/web/src/popup'
import type { SshAsk } from '../pass-fe/web/src/lib/sshAgent'

const ask = await invoke<SshAsk | null>('approval_get')
if (!ask) await getCurrentWindow().destroy()
else mountApproval(ask, (answer) => { void invoke('approval_answer', { answer }) })
