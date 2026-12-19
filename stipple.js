// Grabado en puntos: se dibuja una balanza con sombras en un lienzo oculto y se vuelve a pintar solo con puntos,
// más densos donde la figura es más oscura. Sin imágenes externas; mismo resultado en cada carga.

function azar(semilla) {
  let a = semilla;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let x = Math.imul(a ^ (a >>> 15), 1 | a);
    x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x;
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
  };
}

/** Figura en grises sobre blanco, en un lienzo de 400 x 400. */
function figura() {
  const c = document.createElement('canvas');
  c.width = c.height = 400;
  const g = c.getContext('2d', { willReadFrequently: true });
  g.fillStyle = '#fff';
  g.fillRect(0, 0, 400, 400);
  const sombra = (x0, x1, a, b) => {
    const d = g.createLinearGradient(x0, 0, x1, 0);
    d.addColorStop(0, a);
    d.addColorStop(1, b);
    return d;
  };
  // halo tenue
  const halo = g.createRadialGradient(200, 190, 20, 200, 190, 200);
  halo.addColorStop(0, '#ececec');
  halo.addColorStop(1, '#fff');
  g.fillStyle = halo;
  g.fillRect(0, 0, 400, 400);
  // base escalonada
  g.fillStyle = sombra(110, 290, '#3a3a3a', '#8a8a8a');
  g.fillRect(110, 350, 180, 18);
  g.fillStyle = sombra(135, 265, '#555', '#a5a5a5');
  g.fillRect(135, 334, 130, 16);
  // columna estriada
  for (let i = 0; i < 5; i++) {
    g.fillStyle = sombra(186 + i * 6, 192 + i * 6, '#2c2c2c', '#b5b5b5');
    g.fillRect(186 + i * 6, 96, 6, 238);
  }
  // capitel y remate
  g.fillStyle = sombra(172, 228, '#444', '#999');
  g.fillRect(172, 84, 56, 12);
  g.beginPath();
  g.arc(200, 66, 13, 0, Math.PI * 2);
  g.fillStyle = '#4a4a4a';
  g.fill();
  // brazo, apenas inclinado
  g.save();
  g.translate(200, 92);
  g.rotate(-0.07);
  g.fillStyle = sombra(-150, 150, '#333', '#777');
  g.fillRect(-150, -5, 300, 10);
  g.restore();
  const plato = (x, y, tono) => {
    g.strokeStyle = '#6a6a6a';
    g.lineWidth = 2.5;
    for (const dx of [-46, 46]) {
      g.beginPath();
      g.moveTo(x, y);
      g.lineTo(x + dx, y + 110);
      g.stroke();
    }
    g.beginPath();
    g.moveTo(x - 58, y + 110);
    g.quadraticCurveTo(x, y + 168, x + 58, y + 110);
    g.closePath();
    g.fillStyle = sombra(x - 58, x + 58, tono, '#a0a0a0');
    g.fill();
  };
  plato(51, 102, '#262626');
  plato(349, 82, '#4d4d4d');
  return g.getImageData(0, 0, 400, 400).data;
}

let gris;
export function estampar(lienzo) {
  if (!lienzo) return;
  gris ??= figura();
  const pintar = () => {
    const lado = Math.round(lienzo.clientWidth);
    if (!lado) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    lienzo.width = lienzo.height = lado * dpr;
    const g = lienzo.getContext('2d');
    g.scale(dpr, dpr);
    g.fillStyle = getComputedStyle(lienzo).color;
    const r = azar(1968);
    const k = lado / 400;
    for (let i = 0; i < 90000; i++) {
      const x = r() * 400;
      const y = r() * 400;
      const oscuro = 1 - gris[((y | 0) * 400 + (x | 0)) * 4] / 255;
      if (r() > oscuro ** 0.95) continue;
      g.beginPath();
      g.arc(x * k, y * k, (0.45 + r() * 0.6) * Math.max(k, 0.7), 0, Math.PI * 2);
      g.fill();
    }
  };
  pintar();
  let ancho = lienzo.clientWidth;
  new ResizeObserver(() => {
    if (lienzo.clientWidth !== ancho) {
      ancho = lienzo.clientWidth;
      pintar();
    }
  }).observe(lienzo);
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', pintar);
}
