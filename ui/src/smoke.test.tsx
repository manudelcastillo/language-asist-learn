import { render } from '@testing-library/react'
import { expect, test } from 'vitest'
import App from './App.tsx'

test('App se renderiza sin lanzar', () => {
  expect(() => render(<App />)).not.toThrow()
})
