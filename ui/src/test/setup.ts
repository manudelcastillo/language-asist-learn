import { cleanup } from '@testing-library/react'
import { toast } from 'sonner'
import { afterEach, beforeEach } from 'vitest'
import i18n from '../i18n'

// jsdom no implementa `matchMedia`, que sonner usa para el tema del sistema.
window.matchMedia ??= (query: string) =>
  ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
  }) as unknown as MediaQueryList

// Sin `globals`, Testing Library no desmonta solo entre tests.
beforeEach(async () => {
  await i18n.changeLanguage('es')
})

afterEach(() => {
  // Las notificaciones viven en un almacén global de sonner.
  toast.dismiss()
  cleanup()
  // El router usa el hash de la URL, que jsdom conserva entre tests.
  window.location.hash = ''
})
