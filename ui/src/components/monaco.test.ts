import { describe, expect, test } from 'vitest'
import { languageForPath } from './monaco'

describe('languageForPath', () => {
  test.each([
    ['src/app.ts', 'typescript'],
    ['App.tsx', 'typescript'],
    ['index.js', 'javascript'],
    ['App.jsx', 'javascript'],
    ['package.json', 'json'],
    ['main.py', 'python'],
    ['src/main.rs', 'rust'],
    ['main.go', 'go'],
    ['Main.java', 'java'],
    ['app.rb', 'ruby'],
    ['index.php', 'php'],
    ['main.c', 'c'],
    ['util.h', 'c'],
    ['main.cpp', 'cpp'],
    ['Program.cs', 'csharp'],
    ['styles.css', 'css'],
    ['index.html', 'html'],
    ['README.md', 'markdown'],
    ['run.sh', 'shell'],
    ['ci.yml', 'yaml'],
    ['compose.yaml', 'yaml'],
    ['Cargo.toml', 'ini'],
    ['schema.sql', 'sql'],
    ['lib/app.ex', 'elixir'],
    ['main.swift', 'swift'],
    ['Main.kt', 'kotlin'],
    ['Dockerfile', 'dockerfile'],
    ['docker/Dockerfile', 'dockerfile'],
    ['MAIN.PY', 'python'],
    ['notas.txt', 'plaintext'],
    ['Makefile', 'plaintext'],
    ['.gitignore', 'plaintext'],
  ])('%s → %s', (path, language) => {
    expect(languageForPath(path)).toBe(language)
  })
})
