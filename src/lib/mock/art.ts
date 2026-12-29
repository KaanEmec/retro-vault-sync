// Invented pictures, drawn as SVG. They stand in for artwork in the preview and tests.

const palettes = [
  ['#16123c', '#ff7781', '#ffda89', '#352457', '#0d1439', '#ff7882'],
  ['#05254f', '#57d2d7', '#fff1b6', '#147897', '#042e54', '#ff7f4e'],
  ['#261445', '#bc7bff', '#ffda93', '#58317e', '#170e3d', '#89fdff'],
  ['#a23026', '#f5ab4a', '#fff4cb', '#bb5130', '#482334', '#ffd18a'],
  ['#121849', '#8fa1ff', '#f4b893', '#3f4098', '#121643', '#8effc6'],
  ['#042c30', '#66bd98', '#ffe790', '#207067', '#053744', '#ffb684'],
  ['#52103c', '#ff5172', '#ffe19f', '#9b1e4e', '#280d30', '#ffe278'],
] as const

/** A cover with the title on it, or only its landscape. */
export function art(id: number, title: string, withTitle: boolean): string {
  const [sky, light, sun, mid, ink, pop] = palettes[(id * 5) % palettes.length]!
  const kind = /river|bay|tid|harbor|ferry|meridian/i.test(title)
    ? 0
    : /alp|ridge|peak/i.test(title)
      ? 2
      : /road|rush|rally|drift|courier|run|circuit|burnout|GT/i.test(title)
        ? 1
        : 1 + (id % 4)
  const salt = id + 1
  let scene = `<defs><linearGradient id="a" x2="0" y2="1"><stop stop-color="${sky}"/><stop offset=".62" stop-color="${light}"/><stop offset=".8" stop-color="${sun}"/></linearGradient><linearGradient id="b" x2="0" y2="1"><stop stop-color="${mid}"/><stop offset="1" stop-color="${ink}"/></linearGradient></defs><rect x="-320" y="-90" width="1000" height="620" fill="url(#a)"/>`
  for (let j = 0; j < 58; j++)
    scene += `<circle cx="${((j * 111 + salt * 21) % 550) - 100}" cy="${(j * 71 + salt * 21) % 201}" r="${j % 8 === 0 ? 1.65 : 0.86}" fill="white" opacity=".7"/>`
  scene += `<circle cx="${[214, 186, 100, 230, 190][kind]}" cy="232" r="79" fill="${sun}"/>`
  if (kind === 0) {
    scene += `<path fill="${mid}" d="M-270 290V174L32 235l27-10 24 14 13-5 60 38 49-9 41-26 31 5 97-70 270 87v44Z"/>
 <path fill="${ink}" d="M-300 289V173L5 219l16 21 38-8 24 22 54 34 119-6 48-15 45-45 200-6v79Z"/>
 <path fill="${ink}" d="M59 246l6-48h12l7 48ZM61 196v-5h20v5zm2-6v-11h16v11zm-4-13 12-9 12 9z"/>
 <path fill="${sun}" d="M66 181h10v8H66Z"/><path fill="${sun}" opacity=".4" d="M76 181l143-12-143 19z"/>
 <path d="M-350 286H700v200H-350Z" fill="url(#b)"/>
 <path d="M165 287h100l-27 5 8 4-22 3 17 4-20 3 26 5-26 1 13 6-28 6 16 2-44 5 17-9-27 1 23-8-20-6 26-4-35-5 26-5z" fill="${sun}"/>
 <g stroke="${ink}" stroke-width="2.6" fill="none"><path d="M120 211l9 3 7-7m-2 13 6 3 7-6m134-61 16 6 17-12m-13 25 9 2 8-7"/></g>`
    for (let j = 0; j < 74; j++)
      scene += `<path d="M${((j * 37) % 438) - 41} ${((j * 83) % 152) + 290}l${9 + (j % 9) * 6} -1.2" opacity="${0.28 + (j % 4) / 8}" stroke="${j % 2 ? light : sun}" stroke-width="${1 + (j % 3)}"/>`
    scene += `<path d="M-12 423Q90 366 180 365L50 397Z" fill="#fff" opacity=".78"/><path d="M-12 449Q130 366 189 362L97 400Z" fill="${light}"/>
 <g transform="translate(75,3) rotate(-6,135,345)"><path fill="${ink}" d="M39 338h186l-52 31H53z"/><path fill="${pop}" d="M30 335h204l-17 12H46z"/><path fill="#fffbec" d="M115 330V169Q62 229 45 327Z"/><path fill="${sun}" d="M124 198v132h80Z"/><path d="M124 198l80 132H124Q153 314 124 198" fill="${pop}"/><path stroke="${ink}" stroke-width="4" d="M119 337V151"/><path fill="${pop}" d="M117 151l-34 9 34 4Z"/></g>`
  } else if (kind === 1 || kind === 3) {
    for (let j = 0; j < 51; j++) {
      const h = ((j * 73 + salt * 22) % 112) + 12,
        x = j * 14 - 145
      scene += `<path fill="${j % 2 ? mid : ink}" d="M${x} 311v-${h}h16v${h}z"/><path stroke="${pop}" stroke-width="4" stroke-dasharray="2 6" d="M${x + 6} ${319 - h}v${h - 8}"/>`
    }
    scene += `<path d="M-400 309H680v150H-400Z" fill="${ink}"/>`
    for (let j = 0; j < 21; j++)
      scene += `<path d="M180 308L${(j - 10) * 89} 455" stroke="${j % 4 ? light : pop}" stroke-width="${j % 4 ? 1 : 7}"/>`
    scene += `<path fill="${pop}" d="M66 349l45-35 87-9 69 31 13 33-20 22H63l-17-20z"/><path d="M91 344l30-25 76-6 41 24zM51 362h222l-10 20H60z" fill="${ink}"/><path d="M59 358h55m96-2 51-3" stroke="${sun}" stroke-width="8"/>`
  } else if (kind === 2) {
    scene += `<path fill="${mid}" d="M-390 320 70 210l59 42 94-100 110 98 338-90v300H-390Z"/><path fill="${ink}" d="M-90 400 132 229 222 152l-35 86 30 22 13-25 117 113 230-106v220H-90Z"/><path fill="${sun}" d="M132 229l90-77 75 69-51-25 14 22-36-24-18 23 4-27-29 31 9-19z"/>`
    for (let j = 0; j < 24; j++)
      scene += `<path fill="${j % 2 ? ink : mid}" d="M${((j * 73) % 415) - 40} ${((j * 51) % 77) + 260}l-23 73h46z"/>`
  } else {
    scene += `<circle cx="180" cy="253" r="92" fill="url(#b)"/><ellipse cx="184" cy="263" rx="190" ry="27" transform="rotate(-27 184 263)" stroke="${pop}" stroke-width="8" fill="none"/><path d="M39 377l111-66-48 44-14-2z" fill="${sun}"/><path d="M-120 448l150-80 93 35 77-49 56 34 165-85 90 156z" fill="${ink}"/>`
  }
  if (withTitle) scene += lettering(title, sun)
  const [box, width, height] = withTitle
    ? ['0 0 360 450', 360, 450]
    : ['-144 147 648 298', 648, 298]
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" width="${width}" height="${height}">${scene}</svg>`
  return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg)
}

function lettering(title: string, colour: string): string {
  const [first = '', ...rest] = title.toUpperCase().split(' ')
  const line = (text: string, y: number, size: number, fill: string) =>
    `<text x="180" y="${y}" fill="${fill}" font-family="Arial,Helvetica,sans-serif" font-weight="900" font-size="${size}" text-anchor="middle" textLength="${Math.min(326, text.length * size * 0.77)}" lengthAdjust="spacingAndGlyphs">${text}</text>`
  const lines = rest.length
    ? line(first, 63, 52, '#fff') + line(rest.join(' '), 116, 54, colour)
    : line(first, 99, 58, '#fff')
  return `<g transform="skewX(-6) translate(8,0)">${lines}</g>`
}
