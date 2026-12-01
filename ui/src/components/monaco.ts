// Única puerta de la UI al paquete `monaco-editor`. Se carga bajo demanda
// (import dinámico): va en su propio trozo del build, que solo se descarga
// al abrir un editor. Todo sale del propio build (también el worker y la
// fuente de iconos): nada se pide a la red, como exige la CSP.
//
// Para que pese poco se carga el núcleo del editor con unas pocas
// funciones (buscar, plegar, comentar…), el coloreado sencillo
// ("basic-languages") de los lenguajes de `LANGUAGES` y solo el worker
// genérico del editor: sin los servicios de TypeScript, JSON, CSS ni HTML.

import type * as MonacoApi from 'monaco-editor/editor/editor.api'

export type Monaco = typeof MonacoApi
export type MonacoEditor = MonacoApi.editor.IStandaloneCodeEditor
export type MonacoModel = MonacoApi.editor.ITextModel

/** Lenguaje de Monaco por extensión (en minúsculas). */
const LANGUAGES: Readonly<Record<string, string>> = {
  '.ts': 'typescript',
  '.tsx': 'typescript',
  '.js': 'javascript',
  '.jsx': 'javascript',
  '.json': 'json',
  '.py': 'python',
  '.rs': 'rust',
  '.go': 'go',
  '.java': 'java',
  '.rb': 'ruby',
  '.php': 'php',
  '.c': 'c',
  '.h': 'c',
  '.cpp': 'cpp',
  '.cs': 'csharp',
  '.css': 'css',
  '.html': 'html',
  '.md': 'markdown',
  '.sh': 'shell',
  '.yml': 'yaml',
  '.yaml': 'yaml',
  // No hay coloreado de TOML: el de INI se le parece.
  '.toml': 'ini',
  '.sql': 'sql',
  '.ex': 'elixir',
  '.swift': 'swift',
  '.kt': 'kotlin',
}

/** El id de lenguaje de Monaco para un archivo; `plaintext` si no se conoce. */
export function languageForPath(path: string): string {
  const name = path.slice(path.lastIndexOf('/') + 1)
  if (name === 'Dockerfile') return 'dockerfile'
  const dot = name.lastIndexOf('.')
  if (dot <= 0) return 'plaintext'
  return LANGUAGES[name.slice(dot).toLowerCase()] ?? 'plaintext'
}

/**
 * Registra los lenguajes de `LANGUAGES`; cada uno carga su coloreado la
 * primera vez que se usa. Cada `import` es literal para que el build los
 * encuentre.
 */
function registerLanguages(): Promise<unknown> {
  return Promise.all([
    import('monaco-editor/languages/definitions/typescript/register'),
    import('monaco-editor/languages/definitions/javascript/register'),
    import('monaco-editor/languages/definitions/python/register'),
    import('monaco-editor/languages/definitions/rust/register'),
    import('monaco-editor/languages/definitions/go/register'),
    import('monaco-editor/languages/definitions/java/register'),
    import('monaco-editor/languages/definitions/ruby/register'),
    import('monaco-editor/languages/definitions/php/register'),
    import('monaco-editor/languages/definitions/cpp/register'),
    import('monaco-editor/languages/definitions/csharp/register'),
    import('monaco-editor/languages/definitions/css/register'),
    import('monaco-editor/languages/definitions/html/register'),
    import('monaco-editor/languages/definitions/markdown/register'),
    import('monaco-editor/languages/definitions/shell/register'),
    import('monaco-editor/languages/definitions/yaml/register'),
    import('monaco-editor/languages/definitions/ini/register'),
    import('monaco-editor/languages/definitions/sql/register'),
    import('monaco-editor/languages/definitions/elixir/register'),
    import('monaco-editor/languages/definitions/swift/register'),
    import('monaco-editor/languages/definitions/kotlin/register'),
    import('monaco-editor/languages/definitions/dockerfile/register'),
  ])
}

/** Funciones del editor que se cargan, además del núcleo. */
function loadFeatures(): Promise<unknown> {
  return Promise.all([
    // Iconos (buscar, plegar…): la fuente va en el build.
    import('monaco-editor/features/codicon/register'),
    import('monaco-editor/features/find/register'),
    import('monaco-editor/features/folding/register'),
    import('monaco-editor/features/comment/register'),
    import('monaco-editor/features/bracketMatching/register'),
    import('monaco-editor/features/linesOperations/register'),
    import('monaco-editor/features/multicursor/register'),
    import('monaco-editor/features/wordOperations/register'),
    import('monaco-editor/features/clipboard/register'),
    import('monaco-editor/features/contextmenu/register'),
    import('monaco-editor/features/cursorUndo/register'),
    import('monaco-editor/features/indentation/register'),
    import('monaco-editor/features/wordHighlighter/register'),
  ])
}

/**
 * JSON no tiene coloreado sencillo (solo el servicio completo, con su
 * worker): basta con esta gramática mínima.
 */
const JSON_LANGUAGE: MonacoApi.languages.IMonarchLanguage = {
  tokenizer: {
    root: [
      [/"(?:[^"\\]|\\.)*"(?=\s*:)/, 'type'],
      [/"(?:[^"\\]|\\.)*"/, 'string'],
      [/-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/, 'number'],
      [/\b(?:true|false|null)\b/, 'keyword'],
      [/[{}[\],:]/, 'delimiter'],
    ],
  },
}

const JSON_CONFIGURATION: MonacoApi.languages.LanguageConfiguration = {
  brackets: [
    ['{', '}'],
    ['[', ']'],
  ],
  autoClosingPairs: [
    { open: '{', close: '}' },
    { open: '[', close: ']' },
    { open: '"', close: '"', notIn: ['string'] },
  ],
}

function registerJson(monaco: Monaco): void {
  monaco.languages.register({ id: 'json', extensions: ['.json'], aliases: ['JSON', 'json'] })
  monaco.languages.setMonarchTokensProvider('json', JSON_LANGUAGE)
  monaco.languages.setLanguageConfiguration('json', JSON_CONFIGURATION)
}

/** Color de reserva si una variable falta o no es `#rgb`/`#rrggbb`. */
const FALLBACK_COLOR = '#808080'

export type ThemeName = 'lal-dark' | 'lal-light'

/** El tema de Monaco que corresponde al esquema de color del sistema. */
export function themeFor(dark: boolean): ThemeName {
  return dark ? 'lal-dark' : 'lal-light'
}

/** Un color de las variables de `:root` (se lee ya resuelto, en el momento). */
function cssColor(style: CSSStyleDeclaration, name: string, fallback: string): string {
  const value = style.getPropertyValue(name).trim()
  if (/^#[0-9a-f]{6}$/i.test(value)) return value
  // El minificador de CSS acorta `#ffffff` a `#fff`, y Monaco solo admite seis dígitos.
  const short = /^#([0-9a-f])([0-9a-f])([0-9a-f])$/i.exec(value)
  return short ? `#${short[1]}${short[1]}${short[2]}${short[2]}${short[3]}${short[3]}` : fallback
}

/** Monaco quiere los colores de las reglas sin la almohadilla. */
function bare(color: string): string {
  return color.replace(/^#/, '')
}

/** `#rrggbb` con una transparencia (`aa` en hexadecimal); otro formato, tal cual. */
function withAlpha(color: string, alpha: string): string {
  return /^#[0-9a-f]{6}$/i.test(color) ? `${color}${alpha}` : color
}

/**
 * Define los dos temas de Monaco con los colores de la app: fondo de código,
 * texto y sintaxis salen de las variables de `:root`, así que hay que volver a
 * llamarla cuando cambia el esquema de color del sistema.
 */
export function defineThemes(monaco: Monaco, root: HTMLElement = document.documentElement): void {
  const style = getComputedStyle(root)
  const color = (name: string, fallback = FALLBACK_COLOR) => cssColor(style, name, fallback)
  const rules: MonacoApi.editor.ITokenThemeRule[] = [
    { token: 'keyword', foreground: bare(color('--color-syntax-keyword')) },
    { token: 'string', foreground: bare(color('--color-syntax-string')) },
    { token: 'number', foreground: bare(color('--color-syntax-number')) },
    { token: 'type', foreground: bare(color('--color-syntax-type')) },
    { token: 'predefined', foreground: bare(color('--color-syntax-title')) },
    { token: 'function', foreground: bare(color('--color-syntax-title')) },
    { token: 'comment', foreground: bare(color('--color-syntax-comment')), fontStyle: 'italic' },
    { token: 'tag', foreground: bare(color('--color-syntax-tag')) },
  ]
  const text = color('--color-text')
  const muted = color('--color-syntax-comment')
  const colors = {
    'editor.background': color('--color-code-bg'),
    'editor.foreground': text,
    'editorLineNumber.foreground': muted,
    'editorLineNumber.activeForeground': text,
    'editorCursor.foreground': color('--color-accent'),
    'editor.selectionBackground': withAlpha(color('--color-accent'), '55'),
    'editor.lineHighlightBackground': withAlpha(text, '12'),
    'editorWidget.background': color('--color-surface'),
    'editorWidget.border': color('--color-border'),
  }
  monaco.editor.defineTheme(themeFor(true), { base: 'vs-dark', inherit: true, rules, colors })
  monaco.editor.defineTheme(themeFor(false), { base: 'vs', inherit: true, rules, colors })
}

async function importMonaco(): Promise<Monaco> {
  const [monaco, { default: EditorWorker }] = await Promise.all([
    import('monaco-editor/editor/editor.api'),
    // El worker sale del build y se sirve desde la app (`worker-src 'self'`).
    import('monaco-editor/editor/editor.worker?worker'),
    loadFeatures(),
  ])
  self.MonacoEnvironment = { getWorker: () => new EditorWorker() }
  await registerLanguages()
  registerJson(monaco)
  defineThemes(monaco)
  return monaco
}

/** En jsdom (los tests) Monaco no puede funcionar: ni se intenta. */
function unsupported(): boolean {
  return navigator.userAgent.includes('jsdom')
}

let loading: Promise<Monaco> | null = null

/**
 * Carga Monaco una sola vez. Falla en jsdom o si el trozo no se puede
 * cargar; entonces `CodeEditor` se queda con su `<textarea>` (y el próximo
 * editor que se abra lo vuelve a intentar).
 */
export function loadMonaco(): Promise<Monaco> {
  if (unsupported()) return Promise.reject(new Error('Monaco no funciona en jsdom'))
  loading ??= importMonaco().catch((error: unknown) => {
    loading = null
    throw error
  })
  return loading
}
