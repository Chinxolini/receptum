import { Caso, XLM, precioXlmClp, toHex } from './chain.js';
import { T } from './textos.js';
import { estampar } from './stipple.js';

const PESOS = 50_000;
const RESPALDO = 117.18; // Reflector, 17-12-2026
const EXP = 'https://stellar.expert/explorer/testnet';
const CLAVE = 'receptum-caso';
const $ = (s) => document.querySelector(s);
let idioma = localStorage.getItem('idioma') ?? (navigator.language.startsWith('es') ? 'es' : 'en');
let t = T[idioma];
let precio; // undefined: consultando; null: sin respuesta
let caso = null;
let fojas = [];
let datos = {}; // lo que debe sobrevivir a una recarga
let vista = inicio;
let ticker;
let vuelta = 0; // invalida los avances de un caso abandonado
let etapa = 0; // 1 depósito, 2 entrega, 3 plazo para reclamar, 4 pago
const ETAPA = { Creado: 1, Fondeado: 2, Pagado: 4, Reembolsado: 4 };

const num = (n, d = 2) => n.toLocaleString(idioma === 'es' ? 'es-CL' : 'en-US', { maximumFractionDigits: d });
const xlm = (s) => Number(s) / Number(XLM);
const clpPorXlm = () => precio?.clpPorXlm ?? RESPALDO;

function el(tag, props = {}, ...hijos) {
  const n = Object.assign(document.createElement(tag), props);
  n.append(...hijos.filter(Boolean));
  return n;
}
const p = (texto, className = '') => el('p', { className, textContent: texto });
const boton = (texto, onclick, principal = true) => el('button', { type: 'button', textContent: texto, onclick, className: principal ? 'principal' : '' });
const botones = (...b) => el('div', { className: 'botones' }, ...b);
const enlace = (href, textContent) => el('a', { href, target: '_blank', rel: 'noopener', textContent });
function escena(rol, titulo, ...resto) {
  clearInterval(ticker);
  const camino = el('ol', { className: 'camino' }, ...t.etapas.map((x, i) =>
    el('li', { textContent: x, className: i + 1 < etapa ? 'hecha' : i + 1 === etapa ? 'actual' : '' })));
  camino.children[etapa - 1]?.setAttribute('aria-current', 'step');
  document.body.dataset.plata = etapa >= 2 ? 'contrato' : 'comprador'; // dónde va la moneda de la lámina
  $('#escena').replaceChildren(...[camino, rol && p(t.roles[rol], 'rol quien'), el('h2', { className: 'titulo', textContent: titulo }), ...resto].filter(Boolean));
}
/** Tres puntos que laten mientras la red responde. */
const espera = (texto) => el('p', { className: 'espera suave' }, texto, el('span', { className: 'puntos' }, el('i'), el('i'), el('i')));
function mostrar(f) {
  vista = f;
  f();
}
/** `clave` recibe los textos vigentes, para que la escena siga al cambio de idioma. */
const ocupado = (titulo, texto, rol) => mostrar(() => escena(rol, titulo(t), texto && p(texto(t)), espera(t.trabajando)));
const ocupadoPaso = (paso, rol) => ocupado((x) => x.pasos[paso], null, rol);

function reloj(fin, alVencer) {
  const r = el('p', { className: 'reloj' });
  r.setAttribute('aria-live', 'off');
  const barra = el('div', { className: 'cuenta' }, ...Array.from({ length: 30 }, () => el('i')));
  barra.setAttribute('aria-hidden', 'true');
  const tic = () => {
    const s = Math.max(0, Math.ceil(fin - Date.now() / 1000));
    const hora = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
    if (r.dataset.hora !== hora) { // una casilla por cifra, para que el reloj no baile
      r.dataset.hora = hora;
      r.replaceChildren(...[...hora].map((c) => el('span', { textContent: c, className: c === ':' ? 'dp' : '' })));
    }
    const idos = Math.min(30, Math.floor(Math.max(0, 60 - s) / 2));
    [...barra.children].forEach((d, i) => d.classList.toggle('ido', i < idos));
    if (s === 0) {
      clearInterval(ticker);
      alVencer();
    }
  };
  setTimeout(() => { // espera a que `escena` lo ponga en la página
    if (!r.isConnected) return;
    ticker = setInterval(tic, 250);
    tic();
  });
  return el('div', { className: 'plazo' }, r, barra);
}

// ---- expediente ----
function pintarFojas() {
  const fila = (f, i) => el('li', {},
    el('span', { className: 'foja', textContent: i + 1 }),
    el('span', { className: f.rechazo ? 'no' : '' }, el('b', { textContent: `${t.roles[f.rol]}: ` }), t.pasos[f.paso]),
    f.tx ? enlace(`${EXP}/tx/${f.tx}`, t.ver) : el('span', { className: 'suave', textContent: t.simulado }));
  $('#expediente').replaceChildren(...(fojas.length ? fojas.map(fila) : [p(t.vacio, 'suave')]));
  $('#expediente').scrollTop = 1e6;
}
function guardar() {
  if (caso?.activo) sessionStorage.setItem(CLAVE, JSON.stringify({ ...caso.exportar(), fojas, datos }));
}
function nuevoCaso(monto) {
  const c = new Caso(monto, (f) => {
    if (c !== caso) return;
    fojas.push(f);
    pintarFojas();
    guardar();
  });
  return c;
}

// ---- motor: mira el estado del contrato y hace, o pide, lo que sigue ----
let fallos = 0;
/** Si la red falla, reintenta dos veces desde el estado del contrato antes de pedir ayuda. */
async function intentar(f) {
  const yo = vuelta;
  try {
    await f();
    fallos = 0;
  } catch (e) {
    if (yo !== vuelta) return;
    console.error(e);
    if (caso?.activo && fallos++ < 2) {
      ocupado((x) => x.reintentando);
      await pausa(6000);
      if (yo === vuelta) await intentar(avanzar);
      return;
    }
    fallos = 0;
    mostrar(() => escena(null, t.error, botones(
      boton(t.reintentar, () => (caso?.activo ? intentar(avanzar) : crear(datos.sinEntrega))),
      boton(t.reiniciar, reiniciar, false),
    )));
  }
}
const pausa = (ms) => new Promise((r) => setTimeout(r, ms));
async function avanzar() {
  const yo = vuelta;
  const s = await caso.estado();
  if (yo !== vuelta) return;
  etapa = ETAPA[s.nombre] ?? 3;
  const seguir = async (accion) => {
    await accion();
    if (yo === vuelta) await avanzar();
  };
  // El reloj de la red puede ir unos segundos detrás del nuestro
  const alVencer = () => intentar(async () => {
    ocupado((x) => x.venciendo);
    await pausa(3000);
    if (yo === vuelta) await avanzar();
  });
  const pasado = Date.now() / 1000 > s.plazo + 5;
  if (s.nombre === 'Sustituto' || (pasado && ['Fondeado', 'LlaveRequerida'].includes(s.nombre))) {
    const devolver = () => intentar(() => {
      ocupadoPaso('reembolsa');
      return seguir(() => caso.reembolsar());
    });
    return mostrar(() => escena(null, datos.sinEntrega ? t.sinEntregaVencidoT : t.vencidoT, p(datos.sinEntrega ? t.sinEntregaVencido : t.vencido), botones(pasado && boton(t.devolver, devolver), boton(t.reiniciar, reiniciar, !pasado))));
  }
  switch (s.nombre) {
    case 'Fondeado':
      if (datos.sinEntrega) {
        // 6 s de margen: el reloj de la red puede ir detrás del nuestro
        return mostrar(() => escena('cliente', t.sinEntregaT, reloj(s.plazo + 6, alVencer), p(t.sinEntrega),
          botones(intento(t.probarDevolver, 'sinplazo', 'cliente', 'refund', t.rechazoDevolver))));
      }
      if (!caso.k) return mostrar(entregar);
      ocupadoPaso('entrega', 'proveedor'); // se recargó la página con la entrega en camino
      return seguir(() => caso.entregar());
    case 'EnRevision': {
      const aprobar = () => intentar(() => {
        datos.aprobo = true;
        guardar();
        ocupadoPaso('aprueba', 'cliente');
        return seguir(() => caso.aprobar());
      });
      return mostrar(() => escena('cliente', t.revisionT, reloj(s.plazo, alVencer),
        p(t.avisoRolSimulado, 'rol'), p(t.avisoCliente(horaLocal(s.plazo)), 'caja'), p(t.revision), botones(boton(t.aprobar, aprobar)), p(t.proximo, 'suave')));
    }
    case 'LlaveRequerida':
      ocupadoPaso('revela', 'proveedor');
      return seguir(() => caso.revelar());
    case 'Integridad': {
      const texto = await caso.leerEntrega();
      const leido = () => [p(t.leido, 'rol'), el('p', { className: 'caja bien', textContent: texto })];
      const cobrar = () => intentar(() => {
        ocupadoPaso('paga', 'proveedor');
        return seguir(() => caso.ejecutar());
      });
      const listo = () => mostrar(() => escena('proveedor', t.cobrarT, ...leido(), botones(boton(t.cobrar, cobrar))));
      const fin = s.plazo + 6;
      if (Date.now() / 1000 >= fin) return listo();
      return mostrar(() => escena('cliente', t.integridadT, reloj(fin, listo), p(t.integridad), ...leido()));
    }
    case 'Negociacion':
      return mostrar(() => escena('proveedor', t.negociacionT, reloj(s.plazo, alVencer), p(t.negociacion),
        botones(intento(t.probar, 'sinlaudo', 'proveedor', 'finalize', t.rechazo))));
    case 'Arbitraje':
      return mostrar(arbitrar);
    case 'Laudado':
      ocupado((x) => x.cerrandoT, (x) => x.cerrando);
      if (!s.key && s.client_bps < 10_000 && Date.now() / 1000 < Number(s.key_deadline)) await caso.revelar();
      return seguir(() => caso.cerrarLaudo());
    case 'Reembolsado':
    case 'Pagado': {
      ocupado((x) => x.cerrandoPago);
      if (!datos.pago) { // se guarda antes de retirar: después el contrato informa cero
        const saldos = await caso.saldos();
        datos.pago = Object.fromEntries(Object.entries(saldos).map(([r, x]) => [r, xlm(x)]));
        datos.huella = s.award_hash ? toHex(s.award_hash) : null;
        datos.reembolso = s.nombre === 'Reembolsado';
        guardar();
      }
      await caso.retirar();
      if (yo !== vuelta) return;
      return mostrar(fin);
    }
    default:
      throw new Error(`estado ${s.nombre}`);
  }
}

/** Botón que intenta algo indebido y muestra el rechazo del contrato. El expediente recuerda si ya se probó. */
let probando = false;
function intento(texto, paso, rol, fn, explicar) {
  const previo = fojas.find((f) => f.paso === paso);
  if (previo) return p(explicar(previo.rechazo), 'caja rechazo');
  const b = boton(texto, async () => {
    const yo = vuelta;
    probando = true;
    b.disabled = true;
    await caso.rechazado(paso, rol, fn).catch(console.error); // si la red falla, se puede repetir
    probando = false;
    if (yo === vuelta) vista(); // redibuja la escena vigente, que lee el resultado del expediente
  }, false);
  b.disabled = probando;
  return b;
}
const horaLocal = (s) => new Date(s * 1000).toLocaleTimeString('es-CL', { hourCycle: 'h23' });

// ---- escenas ----
const condiciones = () => el('details', {}, el('summary', { textContent: t.condiciones }), p(datos.condiciones, 'caja'), p(t.condicionesN, 'suave'));
function inicio() {
  const monto = PESOS / clpPorXlm();
  const hora = precio && new Date(precio.hora * 1000).toLocaleString(idioma === 'es' ? 'es-CL' : 'en-US', { dateStyle: 'short', timeStyle: 'short' });
  const tasa = precio === undefined ? t.cargando : precio ? t.tasa(num(clpPorXlm()), hora) : t.tasaVieja(num(RESPALDO));
  etapa = 0;
  const b = boton(t.empezar, () => crear(false));
  const b2 = boton(t.empezarSin, () => crear(true), false);
  b.disabled = b2.disabled = precio === undefined;
  escena(null, t.inicioT,
    el('div', { className: 'precio' }, p(t.encargo, 'rol'), p(`$${num(PESOS, 0)} CLP ≈ ${num(monto)} XLM`, 'monto')), botones(b, b2), p(t.inicio), p(tasa, 'suave'));
}
function crear(sinEntrega) {
  vuelta++;
  const monto = BigInt(Math.round((PESOS / clpPorXlm()) * Number(XLM)));
  const fecha = precio ? new Date(precio.hora * 1000).toISOString() : 'precio guardado el 2026-12-17';
  const texto = `Venta de prueba: una bicicleta usada, aro 26. Precio: ${PESOS} CLP. Tipo de cambio Reflector: 1 XLM = ${clpPorXlm()} CLP, ${fecha}. Plazo de entrega: ${sinEntrega ? '1 minuto' : '1 hora'}; si no hay entrega, el dinero puede volver al comprador. Cuando el vendedor marca la entrega empieza el plazo de 1 minuto para reclamar, aunque el comprador no confirme que recibió. Si no reclama dentro del plazo, el pago avanza. Simulación sin efecto jurídico.`;
  fojas = [];
  datos = { condiciones: texto, sinEntrega };
  caso = nuevoCaso(monto);
  pintarFojas();
  etapa = 1;
  ocupado((x) => x.preparandoT, (x) => x.preparando);
  intentar(async () => {
    await caso.preparar('Bicicleta usada', texto, sinEntrega);
    guardar();
    await avanzar();
  });
}
function entregar() {
  const area = el('textarea', { id: 'informe', name: 'informe', autocomplete: 'off', rows: 4, value: datos.texto ?? t.informe });
  const b = boton(t.entregar, () => intentar(async () => {
    const texto = area.value;
    ocupadoPaso('entrega', 'proveedor');
    await caso.entregar(texto, guardar);
    await avanzar();
  }));
  area.oninput = () => {
    datos.texto = area.value;
    b.disabled = !area.value.trim();
  };
  escena('proveedor', t.entregarT, el('label', {}, t.entregarL, area), p(t.entregarN, 'suave'), botones(b), condiciones());
}
function arbitrar() {
  const parte = datos.parte ?? 30;
  const salida = el('output', { className: 'monto', textContent: `${parte}%` });
  const area = el('textarea', { id: 'laudo', name: 'laudo', autocomplete: 'off', rows: 5, value: datos.laudo ?? t.laudo(parte) });
  area.oninput = () => { datos.laudo = area.value; };
  const rango = el('input', { id: 'parte', type: 'range', min: 0, max: 100, step: 10 });
  rango.value = parte;
  rango.oninput = () => {
    datos.parte = +rango.value;
    salida.textContent = `${rango.value}%`;
    area.value = t.laudo(+rango.value);
    delete datos.laudo;
  };
  const fallar = () => intentar(async () => {
    datos.laudo = area.value;
    guardar();
    const bps = +rango.value * 100;
    ocupadoPaso('falla', 'arbitro');
    await caso.fallar(bps, datos.laudo);
    await avanzar();
  });
  escena('arbitro', t.arbitrajeT, el('label', {}, t.parte, rango), salida, el('label', {}, t.laudoL, area), p(t.laudoN, 'suave'), botones(boton(t.fallar, fallar)));
}
function fin() {
  const { pago, huella, laudo, reembolso } = datos;
  const [titulo, texto] = huella ? [t.finLaudoT, t.finLaudo] : reembolso ? [t.finReembolsoT, datos.sinEntrega ? t.finSinEntrega : t.finReembolso] : [t.finSilencioT(num(pago.proveedor)), datos.aprobo ? t.finAprobado : t.finSilencio];
  const filas = ['proveedor', 'cliente', 'arbitro'].filter((r) => pago[r]).map((r) =>
    el('tr', {}, el('td', { textContent: t.roles[r] }), el('td', { textContent: `${num(pago[r])} XLM` })));
  escena(null, titulo, p(texto),
    el('table', {}, el('tbody', {}, ...filas)), p(t.comision, 'suave'),
    huella && el('div', {}, p(t.huella, 'rol'), laudo && p(laudo, 'caja'), p(huella, 'caja suave')),
    condiciones(),
    botones(boton(t.otra, reiniciar), enlace(`${EXP}/contract/${caso.arb}`, t.contrato)));
  document.body.dataset.plata = huella ? 'contrato' : reembolso ? 'comprador' : 'vendedor';
}
function reiniciar() {
  vuelta++;
  sessionStorage.removeItem(CLAVE);
  caso = null;
  fojas = [];
  datos = {};
  pintarFojas();
  mostrar(inicio);
}

// ---- página ----
let ev = null;
function pintarEvidencia() {
  if (!ev) return;
  const lista = (k) => ev[k].pasos.filter((x) => x.tx || x.rechazado).map((x) => el('li', {}, x.tx ? enlace(x.tx, x.paso) : `${x.paso} (${x.rechazado})`));
  $('#evidencia').replaceChildren(...[['silencio', t.evSilencio], ['laudo', t.evLaudo], ['reembolso', t.evReembolso]].map(([k, titulo]) =>
    el('details', {}, el('summary', { textContent: titulo }), el('ol', {}, ...lista(k)))));
}
function pintarTodo() {
  t = T[idioma];
  document.documentElement.lang = idioma;
  $('#idioma').textContent = t.otro;
  for (const n of document.querySelectorAll('[data-t]')) n.textContent = t[n.dataset.t];
  for (const k of ['hero', 'reglas', 'piezas', 'limites']) $(`#${k}`).innerHTML = t[k].map((x) => `<li>${x}</li>`).join('');
  pintarFojas();
  pintarEvidencia();
  vista();
}
$('#idioma').onclick = () => {
  idioma = idioma === 'es' ? 'en' : 'es';
  localStorage.setItem('idioma', idioma);
  pintarTodo();
};

pintarTodo();
estampar($('#grabado'));
fetch('evidencia-testnet.json').then((r) => r.json()).then((x) => { ev = x; pintarEvidencia(); }).catch(() => {});
Promise.race([precioXlmClp().catch(() => null), pausa(8000)]).then((x) => {
  precio = x ?? null;
  if (vista === inicio) inicio();
});
const previo = JSON.parse(sessionStorage.getItem(CLAVE) ?? 'null');
if (previo) {
  ({ fojas, datos } = previo);
  caso = nuevoCaso(BigInt(previo.monto));
  caso.importar(previo);
  pintarFojas();
  ocupado((x) => x.trabajando);
  intentar(avanzar);
}
