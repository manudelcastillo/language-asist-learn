import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'
import type { UiLanguage } from '../api/types'
import en from './en.json'
import es from './es.json'

// Las claves anidan con '.', así que los kinds de error con punto
// (`ai.auth`) se guardan anidados: `errors.ai.auth`.

/** Idioma inicial antes de cargar los ajustes: el mismo criterio que el core. */
function systemLanguage(): UiLanguage {
  return navigator.language.startsWith('es') ? 'es' : 'en'
}

i18n.on('languageChanged', (lng) => {
  document.documentElement.lang = lng
})

void i18n.use(initReactI18next).init({
  resources: { es: { translation: es }, en: { translation: en } },
  lng: systemLanguage(),
  fallbackLng: 'en',
  supportedLngs: ['es', 'en'],
  interpolation: { escapeValue: false }, // React ya escapa.
  initAsync: false,
})

export default i18n
