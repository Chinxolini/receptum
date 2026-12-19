// Grabado en puntos. Se pinta un paisaje en grises en un lienzo oculto (cordillera, sol, bicicleta) y se vuelve a
// dibujar solo con puntos: más juntos y más gruesos donde la figura es más oscura. En modo oscuro los puntos son la luz.
// Sin imágenes externas; el mismo resultado en cada carga. También dibuja las cintas de ondas que separan secciones.

function azar(semilla) {
  let a = semilla;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let x = Math.imul(a ^ (a >>> 15), 1 | a);
    x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x;
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
  };
}
const gris = (tinta) => {
  const c = Math.round(255 * (1 - tinta));
  return `rgb(${c},${c},${c})`;
};
const suave = (a, b, x) => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

/** Dónde va cada cosa según el ancho: en pantallas angostas la bicicleta ocupa más y el sol se corre a la derecha. */
function composicion(w, h) {
  const angosto = w < 560;
  const R = h * (angosto ? 0.2 : 0.205);
  return { suelo: h * 0.8, piso: h * 0.9, R, bx: angosto ? w * 0.07 + R : w * 0.06 + R, sx: w * (angosto ? 0.74 : 0.47), sy: h * 0.27, sr: h * 0.125 };
}

/** Una fila de cerros: cada uno con una cara a la luz y otra en sombra, y nieve si es alto. */
function cordillera(g, r, w, base, alto, paso, luz, sombra, nieve) {
  for (let x = -paso * r(); x < w + paso; x += paso * (0.55 + 0.7 * r())) {
    const y = base - alto * (0.5 + 0.5 * r());
    const medio = (base - y) * (1.0 + 0.5 * r());
    const pie = x + medio * (0.1 + 0.25 * r());
    const filo = [[x, y]];
    for (let i = 1; i <= 5; i++) filo.push([x + (pie - x) * (i / 5) + (i < 5 ? (r() - 0.5) * medio * 0.14 : 0), y + (base - y) * (i / 5)]);
    const cara = (lado, tono) => {
      g.beginPath();
      g.moveTo(x, y);
      g.lineTo(lado, base);
      for (let i = 5; i >= 0; i--) g.lineTo(filo[i][0], filo[i][1]);
      g.closePath();
      g.fillStyle = tono;
      g.fill();
    };
    const degr = (a, b) => {
      const d = g.createLinearGradient(0, y, 0, base);
      d.addColorStop(0, gris(a));
      d.addColorStop(1, gris(b));
      return d;
    };
    cara(x - medio, degr(luz, luz * 0.7));
    cara(x + medio, degr(sombra, sombra * 0.6));
    if (nieve) {
      // filo oscuro en la ladera iluminada: sin él la cima clara se pierde contra el cielo
      g.beginPath();
      g.moveTo(x - medio * 0.8, y + (base - y) * 0.8);
      g.lineTo(x, y);
      g.strokeStyle = gris(0.78);
      g.lineWidth = Math.max(1.6, alto * 0.035);
      g.stroke();
    }
    if (nieve) {
      const n = (base - y) * 0.36;
      g.beginPath();
      g.moveTo(x, y - 1);
      g.lineTo(x - n * 0.95, y + n * 0.8);
      g.lineTo(x - n * 0.55, y + n * 0.62);
      g.lineTo(x - n * 0.3, y + n);
      g.lineTo(filo[1][0], y + n * 0.7);
      g.lineTo(filo[2][0], filo[2][1]);
      g.closePath();
      g.fillStyle = gris(0.01);
      g.fill();
    }
  }
}

/** Bicicleta de lado. `extra` engrosa los trazos: en blanco sirve de aureola para separarla del fondo. */
function bici(g, x, y, R, tono, extra) {
  g.strokeStyle = tono;
  g.lineCap = g.lineJoin = 'round';
  const L = (ancho, ...pts) => {
    g.lineWidth = ancho * R + extra;
    g.beginPath();
    g.moveTo(x + pts[0] * R, y + pts[1] * R);
    for (let i = 2; i < pts.length; i += 2) g.lineTo(x + pts[i] * R, y + pts[i + 1] * R);
    g.stroke();
  };
  const O = (ancho, cx, cy, radio) => {
    g.lineWidth = ancho * R + extra;
    g.beginPath();
    g.arc(x + cx * R, y + cy * R, radio * R, 0, Math.PI * 2);
    g.stroke();
  };
  for (const cx of [0, 2.5]) {
    if (!extra) {
      g.strokeStyle = gris(0.5);
      for (let k = 0; k < 14; k++) {
        const a = (k / 14) * Math.PI * 2 + cx;
        L(0.022, cx, 0, cx + Math.cos(a) * 0.86, Math.sin(a) * 0.86);
      }
      g.strokeStyle = tono;
    }
    O(0.15, cx, 0, 0.92);
    O(0.09, cx, 0, 0.07);
  }
  L(0.04, 0, -0.08, 1.02, -0.13);
  L(0.04, 0, 0.08, 1.02, 0.25);
  L(0.085, 0, 0, 0.74, -1.2);
  L(0.085, 0, 0, 1.02, 0.06);
  L(0.11, 1.02, 0.06, 0.74, -1.2);
  L(0.11, 0.74, -1.2, 1.98, -1.32);
  L(0.12, 1.02, 0.06, 2.1, -0.95);
  L(0.14, 1.98, -1.32, 2.1, -0.95);
  L(0.09, 2.1, -0.95, 2.24, -0.55, 2.5, 0);
  L(0.07, 0.74, -1.2, 0.69, -1.44);
  L(0.15, 0.47, -1.5, 0.93, -1.47);
  L(0.07, 1.98, -1.32, 1.93, -1.58);
  L(0.085, 1.93, -1.58, 2.2, -1.64, 2.3, -1.52);
  O(0.07, 1.02, 0.06, 0.2);
  L(0.07, 1.02, 0.06, 1.2, 0.4);
  L(0.1, 1.08, 0.42, 1.34, 0.4);
  L(0.07, 1.02, 0.06, 0.86, -0.27);
  L(0.1, 0.74, -0.29, 0.98, -0.29);
}

/** Paisaje en grises. El azul puro marca el disco del sol, que se estampa con el color del sello. */
function paisaje(w, h) {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const g = c.getContext('2d', { willReadFrequently: true });
  const r = azar(1968);
  const { suelo, piso, R, bx, sx, sy, sr } = composicion(w, h);
  const cielo = g.createLinearGradient(0, 0, 0, suelo);
  cielo.addColorStop(0, gris(0));
  cielo.addColorStop(0.28, gris(0.5));
  cielo.addColorStop(0.5, gris(0.44));
  cielo.addColorStop(0.8, gris(0.38));
  cielo.addColorStop(1, gris(0.3));
  g.fillStyle = cielo;
  g.fillRect(0, 0, w, h);
  // rayos y resplandor
  g.fillStyle = 'rgba(255,255,255,.42)';
  for (let k = 0; k < 28; k += 2) {
    const a = (k / 28) * Math.PI * 2 + 0.11;
    const b = ((k + 1) / 28) * Math.PI * 2 + 0.11;
    g.beginPath();
    g.moveTo(sx + Math.cos(a) * sr * 1.25, sy + Math.sin(a) * sr * 1.25);
    g.lineTo(sx + Math.cos(a) * w, sy + Math.sin(a) * w);
    g.lineTo(sx + Math.cos(b) * w, sy + Math.sin(b) * w);
    g.lineTo(sx + Math.cos(b) * sr * 1.25, sy + Math.sin(b) * sr * 1.25);
    g.fill();
  }
  const halo = g.createRadialGradient(sx, sy, sr, sx, sy, sr * 2.1);
  halo.addColorStop(0, 'rgba(255,255,255,1)');
  halo.addColorStop(1, 'rgba(255,255,255,0)');
  g.fillStyle = halo;
  g.fillRect(0, 0, w, h);
  g.beginPath();
  g.arc(sx, sy, sr, 0, Math.PI * 2);
  g.fillStyle = 'rgb(0,0,255)';
  g.fill();
  // nubes: bancos de franjas claras
  g.fillStyle = '#fff';
  for (let i = 0; i < Math.round(w / 300); i++) {
    const cx = r() * w;
    const cy = h * (0.14 + 0.2 * r());
    for (let k = 0; k < 3; k++) {
      g.beginPath();
      g.ellipse(cx + (r() - 0.5) * h * 0.3, cy + k * h * 0.035, h * (0.22 + 0.3 * r()), h * 0.016, 0, 0, Math.PI * 2);
      g.fill();
    }
  }
  // en pantallas angostas la ladera iluminada lleva algo de trama: quedan pocas cimas y en blanco se pierden
  cordillera(g, r, w, suelo, h * 0.42, h * 0.36, w < 560 ? 0.2 : 0.1, 0.82, true);
  cordillera(g, r, w, suelo, h * 0.13, h * 0.2, 0.55, 0.97, false);
  // llano
  const llano = g.createLinearGradient(0, suelo, 0, h);
  llano.addColorStop(0, gris(0.8));
  llano.addColorStop(0.22, gris(0.3));
  llano.addColorStop(1, gris(0.5));
  g.fillStyle = llano;
  g.fillRect(0, suelo, w, h - suelo);
  g.fillStyle = 'rgba(255,255,255,.75)';
  for (let i = 0; i < w / 30; i++) g.fillRect(r() * w, suelo + (h - suelo) * (0.15 + 0.8 * r()), h * (0.1 + 0.5 * r()), Math.max(1.5, h * 0.008));
  // sombra y bicicleta
  g.fillStyle = gris(0.8);
  g.beginPath();
  g.ellipse(bx + 1.35 * R, piso + R * 0.03, R * 2.2, R * 0.09, 0, 0, Math.PI * 2);
  g.fill();
  const by = piso - R;
  bici(g, bx, by, R, '#fff', R * 0.2);
  bici(g, bx, by, R, gris(1), 0);
  return g.getImageData(0, 0, w, h).data;
}

function grabar(lienzo) {
  const w = Math.round(lienzo.clientWidth);
  const h = Math.round(lienzo.clientHeight);
  if (!w || !h) return;
  const t0 = performance.now();
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const estilo = getComputedStyle(lienzo);
  const oscuro = matchMedia('(prefers-color-scheme: dark)').matches;
  const px = paisaje(w, h);
  lienzo.width = w * dpr;
  lienzo.height = h * dpr;
  const g = lienzo.getContext('2d');
  g.scale(dpr, dpr);
  const r = azar(7);
  const celda = w < 560 ? 1.6 : 1.9;
  const tinta = new Path2D();
  const sello = new Path2D();
  const TAU = Math.PI * 2;
  for (let j = 0; j * celda < h; j++) {
    for (let i = 0; i * celda < w; i++) {
      const x = Math.min(w - 1, (i + r()) * celda);
      const y = Math.min(h - 1, (j + r()) * celda);
      const k = ((y | 0) * w + (x | 0)) * 4;
      const sol = px[k + 2] - px[k] > 120;
      const luz = px[k] / 255;
      let d = sol ? 0.92 : oscuro ? luz ** 1.7 * 0.8 : (1 - luz) ** 0.8;
      // se deshace hacia los bordes, como una viñeta de billete
      d *= suave(0, w * 0.05, x) * suave(0, w * 0.05, w - x) * (1 - suave(h * 0.9, h, y)) * (oscuro ? suave(0, h * 0.25, y) : 1);
      // umbral mitad ordenado, mitad azar: los puntos se reparten parejo sin verse como grilla
      const u = 0.5 * ((i * 0.7548776662 + j * 0.5698402909) % 1) + 0.5 * r();
      if (u >= d) continue;
      const radio = (0.36 + 0.68 * d) * (celda / 1.9);
      const ruta = sol ? sello : tinta;
      ruta.moveTo(x + radio, y);
      ruta.arc(x, y, radio, 0, TAU);
    }
  }
  g.fillStyle = estilo.color;
  g.fill(tinta);
  g.fillStyle = estilo.getPropertyValue('--sello').trim() || estilo.color;
  g.fill(sello);
  lienzo.dataset.ms = Math.round(performance.now() - t0);
}

/** Cinta de ondas entrelazadas hechas de puntos, como el fondo de seguridad de un billete. */
function ondear(lienzo) {
  const w = Math.round(lienzo.clientWidth);
  const h = Math.round(lienzo.clientHeight);
  if (!w || !h) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  lienzo.width = w * dpr;
  lienzo.height = h * dpr;
  const g = lienzo.getContext('2d');
  g.scale(dpr, dpr);
  g.fillStyle = getComputedStyle(lienzo).color;
  const ruta = new Path2D();
  for (let k = 0; k < 6; k++) {
    for (let x = 2; x < w - 2; x += 3.2) {
      const borde = suave(0, w * 0.18, x) * suave(0, w * 0.18, w - x);
      const y = h / 2 + Math.sin(x / 46 + (k * Math.PI) / 3) * Math.cos(x / 173 + k) * (h / 2 - 3);
      const radio = (0.35 + 0.75 * Math.abs(Math.cos(x / 92 + k * 0.5))) * borde;
      if (radio < 0.2) continue;
      ruta.moveTo(x + radio, y);
      ruta.arc(x, y, radio, 0, Math.PI * 2);
    }
  }
  g.fill(ruta);
}

export function estampar(lienzo) {
  const todo = () => {
    if (lienzo) grabar(lienzo);
    document.querySelectorAll('canvas.onda').forEach(ondear);
  };
  // después del primer pintado, para no retrasar el texto
  requestAnimationFrame(() => setTimeout(todo));
  let ancho = document.documentElement.clientWidth;
  let turno = 0;
  addEventListener('resize', () => {
    if (document.documentElement.clientWidth === ancho) return;
    ancho = document.documentElement.clientWidth;
    cancelAnimationFrame(turno);
    turno = requestAnimationFrame(todo);
  });
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', todo);
}
