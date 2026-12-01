/**
 * El símbolo de la app: un prompt (`>`) en el color de acento y un cursor
 * (`_`) en el verde de "hecho". Es el mismo dibujo que el icono
 * (`docs/marca/icono.svg`) sin su fondo, y toma los colores del tema.
 */
export default function BrandMark({ size = 20 }: { size?: number }) {
  return (
    <svg className="brand-mark" viewBox="236 260 592 504" width={size} height={size} aria-hidden="true">
      <path className="brand-mark__prompt" d="M292 316 L508 512 L292 708" />
      <rect className="brand-mark__cursor" x="572" y="636" width="200" height="84" rx="42" />
    </svg>
  )
}
