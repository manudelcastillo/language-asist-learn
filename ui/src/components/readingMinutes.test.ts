import { describe, expect, test } from 'vitest'
import { readingMinutes } from './readingMinutes'

const words = (n: number) => Array.from({ length: n }, () => 'palabra').join(' ')

describe('readingMinutes', () => {
  test('un texto vacío cuenta como 1 minuto', () => {
    expect(readingMinutes('')).toBe(1)
  })

  test('200 palabras son 1 minuto y 201, 2', () => {
    expect(readingMinutes(words(200))).toBe(1)
    expect(readingMinutes(words(201))).toBe(2)
  })

  test('los bloques de código cercados no cuentan', () => {
    const code = `\`\`\`js\n${words(1000)}\n\`\`\``
    expect(readingMinutes(`${words(450)}\n\n${code}`)).toBe(3)
    const tilde = `~~~\n${words(1000)}\n~~~`
    expect(readingMinutes(`${words(450)}\n\n${tilde}`)).toBe(3)
  })

  test('un bloque sin cerrar se cuenta hasta el final como código', () => {
    expect(readingMinutes(`${words(10)}\n\`\`\`\n${words(1000)}`)).toBe(1)
  })

  test('el cierre exige el mismo carácter y al menos la longitud de la apertura', () => {
    // Un bloque de 4 comillas que contiene ``` no se cierra con ellas.
    const nested = `\`\`\`\`md\n\`\`\`\n${words(1000)}\n\`\`\`\n\`\`\`\``
    expect(readingMinutes(`${words(10)}\n${nested}\n${words(10)}`)).toBe(1)
    // ~~~ no cierra un bloque de comillas.
    expect(readingMinutes(`\`\`\`\n~~~\n${words(1000)}`)).toBe(1)
    // Texto tras el marcador: no es un cierre.
    expect(readingMinutes(`\`\`\`\n\`\`\` ${words(1000)}`)).toBe(1)
  })
})
