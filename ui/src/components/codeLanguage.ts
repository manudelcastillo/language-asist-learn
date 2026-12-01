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
