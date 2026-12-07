/**
 * The desktop app's entry. The bridge goes first, so the web app's code already sees the desktop fetch and link
 * handling when it starts; then the web app starts exactly as it does at pass.vaultspec.me.
 */
import './bridge'
import '../pass-fe/web/src/main.tsx'
