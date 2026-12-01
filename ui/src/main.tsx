import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { ApiProvider } from './api/ApiContext'
import { TauriClient } from './api/tauriClient'
import App from './App.tsx'
import './i18n'
import './fonts.css'
import './styles.css'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ApiProvider client={new TauriClient()}>
      <App />
    </ApiProvider>
  </StrictMode>,
)
