/** Nombre a la vista de los lenguajes más habituales, por el identificador del bloque. */
const NAMES: Record<string, string> = {
  js: 'JavaScript',
  javascript: 'JavaScript',
  jsx: 'JSX',
  mjs: 'JavaScript',
  ts: 'TypeScript',
  typescript: 'TypeScript',
  tsx: 'TSX',
  py: 'Python',
  python: 'Python',
  rs: 'Rust',
  rust: 'Rust',
  go: 'Go',
  golang: 'Go',
  rb: 'Ruby',
  ruby: 'Ruby',
  java: 'Java',
  kt: 'Kotlin',
  kotlin: 'Kotlin',
  swift: 'Swift',
  c: 'C',
  h: 'C',
  cpp: 'C++',
  'c++': 'C++',
  cs: 'C#',
  csharp: 'C#',
  php: 'PHP',
  sh: 'Shell',
  shell: 'Shell',
  bash: 'Bash',
  zsh: 'Zsh',
  console: 'Terminal',
  html: 'HTML',
  xml: 'XML',
  css: 'CSS',
  scss: 'SCSS',
  json: 'JSON',
  yaml: 'YAML',
  yml: 'YAML',
  toml: 'TOML',
  md: 'Markdown',
  markdown: 'Markdown',
  sql: 'SQL',
  dockerfile: 'Dockerfile',
  docker: 'Dockerfile',
  diff: 'Diff',
  graphql: 'GraphQL',
  lua: 'Lua',
  astro: 'Astro',
  vue: 'Vue',
  svelte: 'Svelte',
}

/**
 * El lenguaje de un bloque de código a partir de la clase de su `<code>`
 * (`language-rust hljs`): su nombre habitual, o el identificador tal cual
 * si no se conoce. `null` si el bloque no declara lenguaje.
 */
export function codeLanguage(className: string | undefined): string | null {
  const id = /(?:^|\s)language-(\S+)/.exec(className ?? '')?.[1]
  if (!id) return null
  return NAMES[id.toLowerCase()] ?? id
}

/**
 * Color de cada lenguaje según GitHub Linguist (`languages.yml`, consultado
 * el 2026-12-01): el que GitHub usa en la barra de lenguajes de un repo.
 * Son datos, no parte del tema: por eso no salen de las variables CSS.
 */
const COLORS: Record<string, string> = {
  JavaScript: '#f1e05a',
  JSX: '#f1e05a',
  TypeScript: '#3178c6',
  TSX: '#3178c6',
  Python: '#3572a5',
  Rust: '#dea584',
  Go: '#00add8',
  Ruby: '#701516',
  Java: '#b07219',
  Kotlin: '#a97bff',
  Swift: '#f05138',
  C: '#555555',
  'C++': '#f34b7d',
  'C#': '#7355dd',
  PHP: '#4f5d95',
  Shell: '#89e051',
  Bash: '#89e051',
  Zsh: '#89e051',
  Terminal: '#89e051',
  HTML: '#e34c26',
  XML: '#0060ac',
  CSS: '#663399',
  SCSS: '#c6538c',
  JSON: '#292929',
  YAML: '#cb171e',
  TOML: '#9c4221',
  Markdown: '#083fa1',
  SQL: '#e38c00',
  Dockerfile: '#384d54',
  GraphQL: '#e10098',
  Lua: '#000080',
  Astro: '#ff5a03',
  Vue: '#41b883',
  Svelte: '#ff3e00',
}

/** Luminancia relativa (WCAG) de un color `#rrggbb`. */
function luminance(hex: string): number {
  const channel = (offset: number) => {
    const value = parseInt(hex.slice(offset, offset + 2), 16) / 255
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
}

/**
 * Fondo y texto de la etiqueta de un lenguaje (por su nombre a la vista):
 * el color del lenguaje y, encima, negro o blanco, el que más contraste dé.
 * `null` si el lenguaje no tiene color conocido.
 */
export function languageColors(name: string): { background: string; text: string } | null {
  const background = COLORS[name]
  if (!background) return null
  const l = luminance(background)
  // Contraste con blanco (1.05 / (l + 0.05)) frente a negro ((l + 0.05) / 0.05).
  const text = 1.05 / (l + 0.05) >= (l + 0.05) / 0.05 ? '#ffffff' : '#000000'
  return { background, text }
}

/** El color del lenguaje de un archivo, por su extensión (o su nombre, p. ej. `Dockerfile`); `null` si no se conoce. */
export function fileColor(fileName: string): string | null {
  const id = fileName.includes('.') ? fileName.slice(fileName.lastIndexOf('.') + 1) : fileName
  const name = NAMES[id.toLowerCase()]
  return (name && COLORS[name]) ?? null
}
