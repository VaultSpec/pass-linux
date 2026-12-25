/**
 * The desktop app's entry. The bridge goes first, so the web app's code already sees the desktop fetch and link
 * handling when it starts; then the web app starts exactly as it does at pass.vaultspec.me.
 * An approval popup (src-tauri/src/approval.rs) opens at #approval and shows only its question.
 */
import './bridge'

if (location.hash.startsWith('#approval')) void import('./approval')
else void import('../pass-fe/web/src/main.tsx')
