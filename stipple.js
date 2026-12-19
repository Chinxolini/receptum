// Lámina en puntos: un puente de piedra de un solo arco entre dos orillas, la del comprador y la del vendedor.
// Se pinta primero en un lienzo oculto como mapa de densidad (cuánta tinta lleva cada zona) y después se vuelve a
// dibujar solo con puntos, como un grabado: la sillería en hiladas rectas, las dovelas en arcos concéntricos,
// el agua en filas onduladas y el follaje en punteado libre. De noche los puntos son la luz.
// La moneda de cobre es un lienzo aparte que la hoja de estilos mueve según dónde está la plata.
// Sin imágenes externas; el mismo resultado en cada carga.
import { T } from './textos.js';

const TAU = Math.PI * 2;

function azar(semilla) {
  let a = semilla;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let x = Math.imul(a ^ (a >>> 15), 1 | a);
    x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x;
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
  };
}
const gris = (d) => {
  const c = Math.round(255 * Math.min(1, Math.max(0, d)));
  return `rgb(${c},${c},${c})`;
};
const suave = (a, b, x) => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

// Densidad de puntos por zona. De día la densidad es sombra; de noche es luz de luna.
const DIA = {
  cielo: [0, 0.05], nube: 0, lejos: 0.34, alamo: [0.5, 0.9], pretil: 0.2, cornisa: 0.92, piedra: 0.46, vario: 0.18, hondo: 0.26,
  junta: 0.07, dovela: [0.22, 0.32], clave: 0.1, filete: 0.95, intrados: [0.97, 0.66], ribera: [0.5, 0.92], agua: [0.12, 0.3],
  canto: 0.95, reflejo: 0.62, brillo: 0.02, onda: 0.5,
};
const NOCHE = {
  cielo: [0, 0.05], nube: 0, lejos: 0.1, alamo: [0.3, 0.1], pretil: 0.78, cornisa: 0.06, piedra: 0.46, vario: 0.2, hondo: -0.2,
  junta: 0.16, dovela: [0.7, 0.58], clave: 0.92, filete: 0.08, intrados: [0.03, 0.14], ribera: [0.3, 0.08], agua: [0.1, 0.03],
  canto: 0.95, reflejo: 0.5, brillo: 0.4, onda: 0.02,
};

/** Las medidas calzan con el paso de las filas de puntos, para que juntas e hiladas caigan sobre una fila entera. */
function medidas(w, h) {
  const paso = w < 420 ? 2.2 : 2.5;
  const fila = (y) => Math.round(y / paso) * paso;
  const agua = fila(h * 0.7);
  const calzada = fila(h * 0.3);
  const R = Math.min((agua - calzada) * 0.74, w * 0.27);
  const dovela = Math.max(3, Math.round((R * 0.17) / paso)) * paso;
  const d = Math.round(Math.max(40, Math.min(78, w * 0.14)));
  return { paso, hilada: paso * 5, agua, calzada, R, dovela, fondo: R * 0.2, cx: w / 2, d, xs: [w * 0.15, w / 2, w * 0.85] };
}

/** Puente, álamos y riberas. Se llama dos veces: derecho y volcado sobre el agua como reflejo. `m` es la máscara de lo orgánico. */
function puente(g, m, w, h, M, C) {
  const { paso, hilada, agua, calzada, R, dovela, fondo, cx } = M;
  const r = azar(1780);
  const alto = agua - calzada;

  // álamos detrás del puente
  for (const [fx, sube, ancho] of [[0.285, 0.22, 0.022], [0.335, 0.13, 0.018], [0.945, 0.25, 0.026], [0.992, 0.14, 0.022]]) {
    const x = w * fx;
    const cima = calzada - h * sube;
    const a = Math.max(7, w * ancho);
    const copa = new Path2D();
    copa.moveTo(x, cima);
    copa.bezierCurveTo(x + a * 0.9, cima + (calzada - cima) * 0.3, x + a * 1.25, calzada, x, calzada + hilada);
    copa.bezierCurveTo(x - a * 1.25, calzada, x - a * 0.9, cima + (calzada - cima) * 0.3, x, cima);
    const luz = g.createLinearGradient(x - a, 0, x + a, 0);
    luz.addColorStop(0, gris(C.alamo[0]));
    luz.addColorStop(1, gris(C.alamo[1]));
    g.fillStyle = luz;
    g.fill(copa);
    if (m) m.fill(copa);
  }

  // paño de sillería: todo el ancho menos el ojo del arco
  const pano = new Path2D();
  pano.rect(0, calzada, w, alto);
  pano.moveTo(cx + R, agua);
  pano.arc(cx, agua, R, 0, Math.PI, true);
  pano.closePath();
  if (m) {
    m.fillStyle = '#000';
    m.fillRect(0, calzada, w, alto);
    m.fillStyle = '#fff';
  }
  g.save();
  g.clip(pano, 'evenodd');
  for (let y = calzada + hilada, n = 0; y < agua; y += hilada, n++) {
    const baja = ((y - calzada) / alto) * C.hondo;
    for (let x = -hilada * 2 * r(); x < w;) {
      const largo = hilada * (1.5 + 1.9 * r());
      g.fillStyle = gris(C.piedra + (r() - 0.5) * C.vario + baja);
      g.fillRect(x, y, largo, hilada);
      g.fillStyle = gris(C.junta);
      g.fillRect(x, y, paso * 0.95, hilada);
      x += largo;
    }
    g.fillStyle = gris(C.junta);
    g.fillRect(0, y + hilada - paso, w, paso);
  }
  // pretil y la sombra de su cornisa
  g.fillStyle = gris(C.pretil);
  g.fillRect(0, calzada, w, hilada);
  g.fillStyle = gris(C.canto);
  g.fillRect(0, calzada, w, paso);
  g.fillStyle = gris(C.cornisa);
  g.fillRect(0, calzada + hilada - paso, w, paso * 2);
  g.restore();

  // dovelas
  const N = Math.max(9, Math.round((Math.PI * (R + dovela / 2)) / (hilada * 1.2)) | 1);
  const cuna = (a0, a1, r0, r1, tono) => {
    g.beginPath();
    g.arc(cx, agua, r1, a0, a1);
    g.arc(cx, agua, r0, a1, a0, true);
    g.closePath();
    g.fillStyle = gris(tono);
    g.fill();
  };
  for (let i = 0; i < N; i++) {
    const a0 = Math.PI + (i * Math.PI) / N;
    const a1 = Math.PI + ((i + 1) * Math.PI) / N;
    cuna(a0, a1, R, R + dovela, C.dovela[i % 2] + (r() - 0.5) * 0.08);
    cuna(a0, a0 + (paso * 0.9) / R, R, R + dovela, C.junta);
  }
  g.lineWidth = paso;
  g.strokeStyle = gris(C.filete);
  g.beginPath();
  g.arc(cx, agua, R + dovela + paso / 2, Math.PI, TAU);
  g.stroke();
  // la clave sobresale del anillo
  const medio = Math.PI * 1.5;
  const ab = (Math.PI / N) * 0.72;
  cuna(medio - ab - 0.02, medio + ab + 0.02, R - paso * 0.4, R + dovela * 1.5 + paso, C.filete);
  cuna(medio - ab, medio + ab, R, R + dovela * 1.5, C.clave);

  // intradós: la bóveda vista un poco de lado
  g.save();
  g.beginPath();
  g.arc(cx, agua, R, Math.PI, TAU);
  g.closePath();
  g.clip();
  const boveda = new Path2D();
  boveda.rect(0, calzada, w, alto);
  boveda.arc(cx - fondo, agua, R, 0, TAU);
  const sombra = g.createLinearGradient(0, agua - R, 0, agua);
  sombra.addColorStop(0, gris(C.intrados[0]));
  sombra.addColorStop(1, gris(C.intrados[1]));
  g.fillStyle = sombra;
  g.fill(boveda, 'evenodd');
  g.restore();

  // riberas por delante, con matorral
  const ribera = (x0, x1, y0) => {
    const orilla = new Path2D();
    orilla.moveTo(x0, agua);
    orilla.lineTo(x0, y0);
    orilla.bezierCurveTo(x0 + (x1 - x0) * 0.55, y0 - alto * 0.04, x0 + (x1 - x0) * 0.7, agua - alto * 0.3, x1, agua);
    orilla.closePath();
    for (let k = 0; k < 5; k++) {
      const t = 0.12 + 0.16 * k;
      const bx = x0 + (x1 - x0) * t;
      const by = y0 + (agua - y0) * t * t * 0.9;
      orilla.moveTo(bx + alto * 0.1, by);
      orilla.ellipse(bx, by, alto * (0.07 + 0.05 * r()), alto * (0.05 + 0.04 * r()), 0, 0, TAU);
    }
    const tierra = g.createLinearGradient(0, y0 - alto * 0.1, 0, agua);
    tierra.addColorStop(0, gris(C.ribera[0]));
    tierra.addColorStop(1, gris(C.ribera[1]));
    g.fillStyle = tierra;
    g.fill(orilla);
    if (m) m.fill(orilla);
  };
  ribera(0, w * 0.2, calzada + alto * 0.42);
  ribera(w, w * 0.82, calzada + alto * 0.55);
}

function pintar(w, h, M, C) {
  const lienzo = (fondo) => {
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    const g = c.getContext('2d', { willReadFrequently: true });
    g.fillStyle = fondo;
    g.fillRect(0, 0, w, h);
    return g;
  };
  const g = lienzo('#000');
  const m = lienzo('#000');
  m.fillStyle = '#fff';
  const { agua, calzada, R, cx } = M;
  const r = azar(26);

  const cielo = g.createLinearGradient(0, h * 0.04, 0, agua);
  cielo.addColorStop(0, gris(C.cielo[0]));
  cielo.addColorStop(1, gris(C.cielo[1]));
  g.fillStyle = cielo;
  g.fillRect(0, 0, w, agua);
  // nubes: bancos de franjas en blanco
  g.fillStyle = gris(C.nube);
  for (let i = 0; i < 3; i++) {
    const nx = w * (0.2 + 0.3 * i + 0.1 * r());
    const ny = calzada * (0.3 + 0.45 * r());
    for (let k = 0; k < 3; k++) {
      g.beginPath();
      g.ellipse(nx + (r() - 0.5) * w * 0.08, ny + k * M.paso * 2, w * (0.07 + 0.08 * r()), M.paso * 1.1, 0, 0, TAU);
      g.fill();
    }
  }
  // la otra orilla, lejos, vista por el ojo del puente
  g.fillStyle = gris(C.lejos);
  for (let x = cx - R; x < cx + R; x += M.paso * 3) {
    g.beginPath();
    g.ellipse(x, agua, M.paso * (2.5 + 2 * r()), M.paso * (1.2 + 2.6 * r()), 0, 0, TAU);
    g.fill();
  }

  puente(g, m, w, h, M, C);

  // agua: el cielo, el puente volcado y las ondas que lo rompen
  const espejo = g.createLinearGradient(0, agua, 0, h);
  espejo.addColorStop(0, gris(C.agua[0]));
  espejo.addColorStop(1, gris(C.agua[1]));
  g.fillStyle = espejo;
  g.fillRect(0, agua, w, h - agua);
  g.save();
  g.beginPath();
  g.rect(0, agua, w, h - agua);
  g.clip();
  g.translate(0, agua);
  g.scale(1, -0.82);
  g.translate(0, -agua);
  g.globalAlpha = C.reflejo;
  puente(g, null, w, h, M, C);
  g.restore();
  for (let i = 0; i < w * 0.5; i++) {
    const y = agua + (h - agua) * r() ** 0.8;
    const largo = w * (0.02 + 0.09 * r());
    g.fillStyle = gris(r() < 0.72 ? C.brillo : C.onda);
    g.fillRect(r() * w - largo / 2, Math.round(y / M.paso) * M.paso, largo, M.paso);
  }
  return { tono: g.getImageData(0, 0, w, h).data, masa: m.getImageData(0, 0, w, h).data };
}

function grabar(lienzo) {
  const w = Math.round(lienzo.clientWidth);
  const h = Math.round(lienzo.clientHeight);
  if (!w || !h) return null;
  const t0 = performance.now();
  const noche = matchMedia('(prefers-color-scheme: dark)').matches;
  const M = medidas(w, h);
  const { paso, agua, calzada, R, dovela, fondo, cx } = M;
  const { tono, masa } = pintar(w, h, M, noche ? NOCHE : DIA);
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  lienzo.width = w * dpr;
  lienzo.height = h * dpr;
  const g = lienzo.getContext('2d');
  g.scale(dpr, dpr);
  const r = azar(7);
  const ruta = new Path2D();
  const punto = (x, y, radio) => {
    ruta.moveTo(x + radio, y);
    ruta.arc(x, y, radio, 0, TAU);
  };
  const en = (x, y) => (Math.min(h - 1, Math.max(0, y | 0)) * w + Math.min(w - 1, Math.max(0, x | 0))) * 4;
  // se deshace hacia los bordes, como una viñeta
  const borde = (x, y) => suave(0, w * 0.035, x) * suave(0, w * 0.035, w - x) * (1 - suave(h * 0.86, h, y));
  const enArco = (x, y) => {
    if (y >= agua) return false;
    const d = Math.hypot(x - cx, y - agua);
    if (d > R + dovela) return false;
    return d >= R || Math.hypot(x - cx + fondo, y - agua) > R;
  };
  const s = paso * 0.94;
  const rmax = paso * 0.53;
  const marcar = (x, y) => {
    const d = (tono[en(x, y)] / 255) * borde(x, y);
    if (d >= 0.045) punto(x, y, rmax * Math.sqrt(d));
  };

  // hiladas rectas; bajo el agua, onduladas
  for (let k = 0; (k + 0.5) * paso < h; k++) {
    const y0 = (k + 0.5) * paso;
    const mojado = y0 > agua;
    for (let x0 = (k % 2 ? s : s / 2); x0 < w; x0 += s) {
      const x = x0 + (r() - 0.5) * 0.5;
      let y = y0 + (r() - 0.5) * 0.4;
      if (mojado) y = Math.max(agua + 0.5, y + Math.sin(x * 0.075 + k * 1.9) * 1.1);
      else if (masa[en(x, y)] > 128 || enArco(x, y)) continue;
      marcar(x, y);
    }
  }
  // dovelas e intradós, en arcos concéntricos
  for (let radio = R + dovela - paso / 2, n = 0; radio > R - fondo; radio -= paso, n++) {
    const da = s / radio;
    for (let a = Math.PI + (n % 2 ? da : da / 2); a < TAU; a += da) {
      const x = cx + Math.cos(a) * radio;
      const y = agua + Math.sin(a) * radio;
      if (radio < R && Math.hypot(x - cx + fondo, y - agua) <= R) continue;
      marcar(x, y);
    }
  }
  // follaje y tierra, en punteado libre
  const c = paso * 0.88;
  for (let j = 0; j * c < agua; j++) {
    for (let i = 0; i * c < w; i++) {
      if (masa[en((i + 0.5) * c, (j + 0.5) * c)] < 128) continue;
      const x = (i + r()) * c;
      const y = (j + r()) * c;
      const d = (tono[en(x, y)] / 255) * borde(x, y);
      if (r() < d) punto(x, y, c * (0.36 + 0.26 * d));
    }
  }
  // de noche, estrellas
  if (noche) {
    for (let n = 0; n < w * 0.14; n++) {
      const x = r() * w;
      const y = r() * calzada * 0.92;
      const radio = 0.35 + 0.75 * r() ** 3;
      if (masa[en(x, y)] < 128) punto(x, y, radio * borde(x, y));
    }
  }
  g.fillStyle = getComputedStyle(lienzo).color;
  g.fill(ruta);
  lienzo.dataset.ms = Math.round(performance.now() - t0);
  return M;
}

/** Moneda de cobre: grafila de puntos y estrella facetada, como los pesos antiguos. */
function acunar(lienzo, d) {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  lienzo.width = lienzo.height = d * dpr;
  const g = lienzo.getContext('2d');
  g.scale(dpr, dpr);
  const e = getComputedStyle(lienzo);
  const cobre = e.getPropertyValue('--cobre').trim();
  const claro = e.getPropertyValue('--moneda-luz').trim();
  const oscuro = e.getPropertyValue('--moneda-sombra').trim();
  const R = d / 2;
  g.translate(R, R);
  g.fillStyle = cobre;
  g.beginPath();
  g.arc(0, 0, R - 0.5, 0, TAU);
  g.fill();
  g.strokeStyle = oscuro;
  g.lineWidth = Math.max(1, d * 0.03);
  g.beginPath();
  g.arc(0, 0, R * 0.9, 0, TAU);
  g.stroke();
  g.fillStyle = claro;
  const n = Math.round((TAU * R * 0.74) / Math.max(3.4, d * 0.075));
  for (let i = 0; i < n; i++) {
    const a = (i / n) * TAU;
    g.beginPath();
    g.arc(Math.cos(a) * R * 0.74, Math.sin(a) * R * 0.74, Math.max(0.8, d * 0.02), 0, TAU);
    g.fill();
  }
  for (let i = 0; i < 10; i++) {
    const a0 = -Math.PI / 2 + (i * Math.PI) / 5;
    const a1 = a0 + Math.PI / 5;
    const r0 = i % 2 ? R * 0.21 : R * 0.55;
    const r1 = i % 2 ? R * 0.55 : R * 0.21;
    g.beginPath();
    g.moveTo(0, 0);
    g.lineTo(Math.cos(a0) * r0, Math.sin(a0) * r0);
    g.lineTo(Math.cos(a1) * r1, Math.sin(a1) * r1);
    g.closePath();
    g.fillStyle = i % 2 ? oscuro : claro;
    g.fill();
  }
}

export function estampar(lienzo) {
  if (!lienzo) return;
  const lamina = lienzo.parentElement;
  const moneda = lamina.querySelector('.moneda');
  const todo = () => {
    const M = grabar(lienzo);
    if (!M) return;
    const { d, xs, calzada } = M;
    acunar(moneda, d);
    const s = lamina.style;
    s.setProperty('--d', `${d}px`);
    s.setProperty('--y', `${calzada - d + 1}px`);
    xs.forEach((x, i) => {
      s.setProperty(`--x${i}`, `${x - d / 2}px`);
      s.setProperty(`--g${i}`, `${((x - xs[0]) / (d / 2)).toFixed(3)}rad`);
    });
    lamina.classList.add('lista');
  };
  const rotular = () => {
    const roles = (T[document.documentElement.lang] ?? T.es).roles;
    for (const n of lamina.querySelectorAll('[data-rol]')) n.textContent = roles[n.dataset.rol];
  };
  rotular();
  new MutationObserver(rotular).observe(document.documentElement, { attributeFilter: ['lang'] });
  // después del primer pintado, para no retrasar el texto
  requestAnimationFrame(() => setTimeout(todo));
  let ancho = lienzo.clientWidth;
  let turno = 0;
  addEventListener('resize', () => {
    if (lienzo.clientWidth === ancho) return;
    ancho = lienzo.clientWidth;
    cancelAnimationFrame(turno);
    turno = requestAnimationFrame(todo);
  });
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', todo);
}
