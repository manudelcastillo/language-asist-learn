import { cleanup } from '@testing-library/react'
import { afterEach, beforeEach } from 'vitest'
import i18n from '../i18n'

// Sin `globals`, Testing Library no desmonta solo entre tests.
beforeEach(async () => {
  await i18n.changeLanguage('es')
})

afterEach(() => {
  cleanup()
  // El router usa el hash de la URL, que jsdom conserva entre tests.
  window.location.hash = ''
})
