import { screen } from '@testing-library/react'
import { RouterProvider, createMemoryRouter } from 'react-router'
import { expect, test } from 'vitest'
import { FakeClient } from '../api/fakeClient'
import { renderWithApp } from '../test/renderWithApp'
import StyleGuide from './StyleGuide'

test('la muestra de estilo se pinta dentro del router de la app', async () => {
  const router = createMemoryRouter([{ path: '/estilo', element: <StyleGuide /> }], { initialEntries: ['/estilo'] })
  await renderWithApp(<RouterProvider router={router} />, new FakeClient())
  expect(screen.getByRole('heading', { level: 1, name: 'Guía de estilo' })).toBeTruthy()
})
