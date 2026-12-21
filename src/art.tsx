// Small, original pixel sprites. All coordinates are on integer grids.
function Sprite({ rows, colors, size }: { rows: string[]; colors: Record<string, string>; size: number }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox={`0 0 ${rows[0].length} ${rows.length}`}
      shapeRendering="crispEdges"
    >
      {Object.entries(colors).map(([key, fill]) => (
        <path
          key={key}
          fill={fill}
          d={rows
            .map((row, y) => [...row].map((c, x) => (c === key ? `M${x} ${y}h1v1h-1z` : '')).join(''))
            .join('')}
        />
      ))}
    </svg>
  )
}

export function Logo() {
  return (
    <Sprite
      size={34}
      colors={{ m: '#54dfa2', l: '#a7ffd1', d: '#289a79', b: '#182633', w: '#ddfff1' }}
      rows={[
        '.llllllllllll...',
        'lmmmbbbbbbbbm...',
        'lmmlwwwwbbwlmm..',
        'lmmlwwwwbbwlmmm.',
        'lmmlwwwwbbwlmmmd',
        'lmmlwwwwwwwlmmmd',
        'lmmdddddddddmmmd',
        'lmmmmmmmmmmmmmmd',
        'lmmbbbbbbbbbbmmd',
        'lmmbwwwwwwwwbmmd',
        'lmmbwddddddwbmmd',
        'lmmbwwwwwwwwbmmd',
        'lmmbwddddddwbmmd',
        'lmmbwwwwwwwwbmmd',
        'lmmbbbbbbbbbbmmd',
        '.dddddddddddddd.',
      ]}
    />
  )
}

export function Gem({ hue }: { hue: number }) {
  const colors = Object.fromEntries(
    [
      ['a', 91],
      ['b', 76],
      ['c', 63],
      ['d', 51],
      ['e', 38],
      ['f', 27],
    ].map(([k, l]) => [k, `hsl(${hue} 88% ${l}%)`]),
  )
  return (
    <Sprite
      size={40}
      colors={colors}
      rows={[
        '................',
        '.......aa.......',
        '......aabb......',
        '.....aabbbc.....',
        '....aabbbcdc....',
        '...aababbcddc...',
        '...ababbccdde...',
        '...abbbcccdde...',
        '...abbcccddde...',
        '...abcccdddde...',
        '...bccdddeeee...',
        '....cdddeeee....',
        '.....ddeeff.....',
        '......eeff......',
        '.......ff.......',
        '................',
      ]}
    />
  )
}

export function Chest() {
  return (
    <svg className="chest" aria-hidden="true" viewBox="0 0 48 36" shapeRendering="crispEdges">
      <path fill="#0b121d" opacity=".58" d="M7 32h34v1h-3v1H10v-1H7z" />
      <path fill="#281c25" d="M10 15H9V9h1V7h2V5h24v2h2v2h1v6h-1v3h1v13h-2v2H11v-2H9V18h1z" />
      <path fill="#ad5526" d="M11 14V9h1V8h2V7h20v1h2v1h1v5H11zm0 6h26v11H11z" />
      <path fill="#e78334" d="M13 8h22v2H13zM11 10h26v2H11zM12 21h24v2H12zm0 4h24v1H12z" />
      <path fill="#70321e" d="M11 12h26v1H11zm1 11h24v1H12zm0 4h24v2H12z" />
      <path
        fill="#ffb632"
        d="M11 13V9h1V7h2V6h20v1h2v2h1v4h-3V9h-2V8H16v1h-2v4zM10 13h28v2H10zm0 5h28v3H10zm1 3h3v8h20v-8h3v8h1v2H10v-2h1z"
      />
      <path
        fill="#ffe582"
        d="M13 7h21v1H13zM11 9h2v4h-2zm23 0h2v4h-2zm-24 4h27v1H10zm0 5h28v1H10zm1 3h1v7h-1zm23 0h1v7h-1zm-23 8h25v1H11z"
      />
      <path
        fill="#71341b"
        d="M15 8h1v5h-1zm17 0h1v5h-1zM14 21h1v8h-1zm19 0h1v8h-1zM11 30h2v1h-2zm24 0h2v1h-2z"
      />
      <path fill="#fff497" d="M11 15h26v2H11z" />
      <path fill="#fffbd0" d="M15 15h18v2H15z" />
      <path fill="#452533" d="M20 17h8v8h-1v1h-6v-1h-1z" />
      <path fill="#ffa921" d="M21 18h6v6h-1v1h-4v-1h-1z" />
      <path fill="#ffec74" d="M21 18h6v2h-5v4h-1z" />
      <path fill="#472332" d="M23 20h2v3h-2z" />
      <path fill="#fffec5" d="M11 13h4v1h-4zm0 5h3v1h-3zm10 0h4v1h-4z" />
      <path
        fill="#ffda62"
        d="M5 8h1V6h1v2h1v1h2v1H8v1H7v2H6v-2H5v-1H3V9h2zm35 7h1v-2h1v2h2v1h-2v2h-1v-2h-2v-1zM31 2h2v2h-2zM5 22h2v2H5z"
      />
      <path
        fill="#fff4b1"
        d="M39 4h1V2h1v2h2v1h-2v2h-1V5h-2V4zM15 2h1V0h1v2h2v1h-2v2h-1V3h-2V2zM6 9h1v1H6z"
      />
    </svg>
  )
}

// Seeded so the mountain contours, lights and trees never shift on a re-render.
function scenery() {
  let seed = 41
  const rand = () => (seed = (seed * 16807) % 2147483647) / 2147483647
  const layers = [0, 1, 2, 3].map((layer) => {
    let path = '',
      trees = '',
      shade = '',
      noise = 0
    for (let x = 0; x < 480; x += 2) {
      const edge = Math.abs(x - 240) / 240
      noise = noise * 0.92 + rand() * 3 - 1.5
      const y = Math.round(
        153 +
          layer * 9 -
          edge ** 1.8 * (65 - layer * 9) +
          noise +
          Math.sin(x * 0.058 + layer * 3) * 6 +
          Math.sin(x * 0.114 + layer) * 3,
      )
      path += `M${x} ${y}h2V186h-2z`
      if (layer < 2) shade += `M${x} ${y}h2v${Math.round(rand() * 5) + 1}h-2z`
      if (layer > 0 && rand() < 0.52) {
        const height = Math.round((rand() * 0.65 + 0.35) * (6 + edge ** 2 * layer * 17))
        trees += `M${x} ${y - height}h1v${height + 1}h-1z`
        for (let j = 2; j < height; j += 2) {
          const r = Math.floor(j * 0.195 * (0.6 + (j % 8) / 12))
          trees += `M${x - r} ${y - height + j}h${2 * r + 1}v2h-${2 * r + 1}z`
        }
      }
    }
    return (
      <g key={layer} fill={`var(--ridge${layer})`}>
        <path d={path + trees} />
        <path d={shade} fill="var(--mist)" opacity=".23" />
      </g>
    )
  })
  const stars = Array.from({ length: 92 }, (_, i) => {
    const x = Math.floor(rand() * 476) + 2,
      y = Math.floor(rand() * 136) + 6
    if (x > 150 && x < 330 && y > 45) return null
    return (
      <path
        key={i}
        opacity={rand() * 0.6 + 0.22}
        d={`M${x} ${y}h1v1h-1z` + (i % 9 ? '' : `M${x - 1} ${y}h3v1h-3zM${x} ${y - 1}h1v3h-1z`)}
      />
    )
  })
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 480 180"
      preserveAspectRatio="none"
      shapeRendering="crispEdges"
      className="landscape"
    >
      <g fill="var(--star)">{stars}</g>
      {layers}
    </svg>
  )
}
export const landscape = scenery()
