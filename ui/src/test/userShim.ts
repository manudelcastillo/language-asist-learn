import { fireEvent } from '@testing-library/react'

/** Acciones de usuario mínimas sobre `fireEvent` (el proyecto no usa user-event). */
export const userShim = {
  click: (el: HTMLElement) => fireEvent.click(el),
  type: (el: HTMLElement, text: string) => fireEvent.change(el, { target: { value: text } }),
}
