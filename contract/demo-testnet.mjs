// Demo en la TESTNET de Stellar (sin dinero real). Todos los roles son cuentas de prueba nuestras.
// Uso: node demo-testnet.mjs <silencio|laudo|reembolso> <arbitro-demo.wasm> <mandatario.wasm>
import { spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [caso, wasmArb, wasmMan] = process.argv.slice(2);
if (!['silencio', 'laudo', 'reembolso'].includes(caso) || !wasmArb || !wasmMan) {
  console.error('Uso: node demo-testnet.mjs <silencio|laudo|reembolso> <arbitro-demo.wasm> <mandatario.wasm>');
  process.exit(1);
}
const TW_WASM = '7c3f7b2af92ad86092708b23babf80f9e1308d7f3ce18b703b9499192ecc934b'; // ya publicado en testnet
const ROLES = ['deployer', 'cliente', 'proveedor', 'arbitro', 'sustituto', 'twfee'];
const XLM = 10_000_000n;
const MONTO = 100n * XLM;
const HONORARIO = 10n * XLM;
const tmp = mkdtempSync(join(tmpdir(), 'arbitro-demo-'));
const pasos = [];
const sha = (b) => createHash('sha256').update(b).digest('hex');
const cuenta = (r) => `arb-demo-${r}`;

function cli(args) {
  const r = spawnSync('stellar', args, { encoding: 'utf8' });
  if (r.error) throw r.error;
  return { ok: r.status === 0, out: r.stdout.trim(), err: r.stderr };
}
function tx(nombre, args, quien = 'deployer') {
  const r = cli([...args.slice(0, 2), '--network', 'testnet', '--source-account', cuenta(quien), ...args.slice(2)]);
  if (!r.ok) throw new Error(`${nombre}: ${r.err}`);
  const hashes = [...r.err.matchAll(/\b[0-9a-f]{64}\b/g)].map((m) => m[0]);
  const url = r.err.match(/https:\/\/stellar\.expert\/\S*tx\/[0-9a-f]{64}/)?.[0];
  const link = url ?? (hashes.length ? `https://stellar.expert/explorer/testnet/tx/${hashes.at(-1)}` : null);
  pasos.push({ paso: nombre, firma: quien, tx: link });
  console.log(`OK  ${nombre}  ${link ?? ''}`);
  return r.out.replace(/^"|"$/g, '');
}
const inv = (id, nombre, fn, quien, ...a) => tx(nombre, ['contract', 'invoke', '--id', id, '--', fn, ...a], quien);
function vista(id, fn, ...a) {
  const r = cli(['contract', 'invoke', '--id', id, '--network', 'testnet', '--source-account', cuenta('deployer'), '--send', 'no', '--', fn, ...a]);
  if (!r.ok) throw new Error(`${fn}: ${r.err}`);
  return JSON.parse(r.out);
}
function debeFallar(id, nombre, codigo, fn, quien, ...a) {
  const r = cli(['contract', 'invoke', '--id', id, '--network', 'testnet', '--source-account', cuenta(quien), '--', fn, ...a]);
  if (r.ok || !r.err.includes(`#${codigo})`)) throw new Error(`${nombre}: se esperaba el error ${codigo}\n${r.err}`);
  pasos.push({ paso: nombre, firma: quien, rechazado: `error ${codigo}` });
  console.log(`NO  ${nombre}  (rechazado, error ${codigo})`);
}
async function esperarPlazo() {
  const fin = Number(vista(ARB, 'get_state').deadline);
  const ms = fin * 1000 - Date.now() + 10_000;
  console.log(`... esperando ${Math.max(0, Math.round(ms / 1000))} s a que venza el plazo`);
  if (ms > 0) await new Promise((r) => setTimeout(r, ms));
}
// sha256 del XDR de ScVal::Vec(Some([String...])), igual que `milestones_hash` en el contrato
function hashHitos(descs) {
  const u32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32BE(n); return b; };
  const partes = [u32(16), u32(1), u32(descs.length)];
  for (const d of descs) {
    const b = Buffer.from(d, 'utf8');
    partes.push(u32(14), u32(b.length), b, Buffer.alloc((4 - (b.length % 4)) % 4));
  }
  return sha(Buffer.concat(partes));
}

// 1. Cuentas de prueba (las claves quedan en la configuración de stellar-cli, fuera del repositorio)
const dir = {};
for (const r of ROLES) {
  if (!cli(['keys', 'address', cuenta(r)]).ok) {
    const g = cli(['keys', 'generate', cuenta(r), '--network', 'testnet', '--fund']);
    if (!g.ok) throw new Error(g.err);
  }
  dir[r] = cli(['keys', 'address', cuenta(r)]).out;
}
const token = cli(['contract', 'id', 'asset', '--asset', 'native', '--network', 'testnet']).out;

// 2. Despliegue
const hMan = tx('Subir Mandatario', ['contract', 'upload', '--wasm', wasmMan]);
const hArb = tx('Subir Árbitro', ['contract', 'upload', '--wasm', wasmArb]);
const ESC = tx('Desplegar escrow de Trustless Work', ['contract', 'deploy', '--wasm-hash', TW_WASM]);
const hito = 'Informe de prueba entregado';
const H = 3600;
const cfg = {
  escrow: ESC, escrow_wasm: TW_WASM, mandatario_wasm: hMan, tw_fee: dir.twfee, token,
  client: dir.cliente, provider: dir.proveedor, arbiter: dir.arbitro, substitute: dir.sustituto,
  terms_hash: sha('Condiciones de prueba. La entrega inicia el plazo para reclamar, aunque el cliente no confirme que recibió. Simulación sin efecto jurídico.'),
  fee_amount: String(HONORARIO), min_bond: String(XLM), bond_return_bps: 5000,
  amount: String(MONTO), milestones_hash: hashHitos([hito]),
  dur: {
    activation: H, delivery: caso === 'reembolso' ? 60 : H, review: caso === 'silencio' ? 60 : H, reveal_grace: H,
    integrity: 60, negotiation: 60, arbiter: H, substitute: H, finalize_wait: H,
  },
};
const fCfg = join(tmp, 'cfg.json');
writeFileSync(fCfg, JSON.stringify(cfg));
const ARB = tx('Desplegar Árbitro', ['contract', 'deploy', '--wasm-hash', hArb, '--', '--c-file-path', fCfg]);
const MAN = vista(ARB, 'mandatario');
const esc = {
  amount: String(MONTO), description: 'Encargo de prueba', engagement_id: `demo-${caso}`,
  flags: { disputed: false, released: false, resolved: false },
  milestones: [{ approved: false, description: hito, evidence: '', status: 'pendiente' }],
  platform_fee: 0, receiver_memo: 0,
  roles: { approver: MAN, service_provider: MAN, platform: MAN, release_signer: ARB, dispute_resolver: ARB, receiver: ARB },
  title: 'Informe de prueba', trustline: { address: token },
};
const fEsc = join(tmp, 'esc.json');
writeFileSync(fEsc, JSON.stringify(esc));
inv(ESC, 'Inicializar escrow', 'initialize_escrow', 'deployer', '--escrow_properties-file-path', fEsc);

// 3. Acuerdo
inv(ARB, 'El árbitro acepta el cargo', 'accept_appointment', 'arbitro', '--who', dir.arbitro);
inv(ARB, 'El sustituto acepta el cargo', 'accept_appointment', 'sustituto', '--who', dir.sustituto);
inv(ARB, 'El cliente deposita medio honorario', 'deposit_fees', 'cliente', '--party', dir.cliente);
inv(ARB, 'El proveedor deposita medio honorario', 'deposit_fees', 'proveedor', '--party', dir.proveedor);
inv(ESC, 'El cliente deposita el pago', 'fund_escrow', 'cliente', '--signer', dir.cliente, '--expected_escrow-file-path', fEsc, '--amount', String(MONTO));
inv(ARB, 'Activar', 'activate', 'deployer');

// 4. Entrega
const llave = randomBytes(32);
const raiz = sha('Contenido del informe de prueba');
if (caso !== 'reembolso') inv(ARB, 'El proveedor entrega y se abre la revisión', 'commit_delivery', 'proveedor', '--root', raiz, '--hk', sha(llave));

if (caso === 'silencio') {
  debeFallar(ARB, 'Cobrar antes de que venza la revisión', 1, 'execute', 'proveedor');
  await esperarPlazo(); // el cliente no firma nada más desde que depositó
  inv(ARB, 'El proveedor revela la llave', 'reveal_key', 'proveedor', '--k', llave.toString('hex'));
  await esperarPlazo();
  inv(ARB, 'Se libera el pago por silencio', 'execute', 'proveedor');
} else if (caso === 'reembolso') {
  debeFallar(ARB, 'Pedir la devolución antes del plazo', 3, 'refund', 'cliente');
  await esperarPlazo();
  debeFallar(ARB, 'El proveedor entrega fuera de plazo', 2, 'commit_delivery', 'proveedor', '--root', raiz, '--hk', sha(llave));
  inv(ARB, 'Se devuelve el dinero al cliente', 'refund', 'deployer'); // lo pide un tercero: no exige firma del cliente
} else {
  inv(ARB, 'El cliente objeta', 'object', 'cliente', '--client', dir.cliente, '--items_hash', sha('Falta el anexo 2'));
  await esperarPlazo();
  debeFallar(ARB, 'Pagar sin laudo', 1, 'finalize', 'proveedor');
  const laudo = 'LAUDO DE PRUEBA. Simulación sin efecto jurídico. 30% al cliente y 70% al proveedor.';
  debeFallar(ARB, 'El proveedor intenta fallar a su favor', 4, 'rule', 'proveedor', '--who', dir.proveedor, '--client_bps', '0', '--award_hash', sha(laudo));
  inv(ARB, 'El árbitro falla 30/70 y registra el hash del laudo', 'rule', 'arbitro', '--who', dir.arbitro, '--client_bps', '3000', '--award_hash', sha(laudo));
  inv(ARB, 'El proveedor revela la llave', 'reveal_key', 'proveedor', '--k', llave.toString('hex'));
  debeFallar(ARB, 'Pagar antes de la espera del laudo', 3, 'finalize', 'proveedor');
  inv(ARB, 'El cliente desiste de impugnar', 'desist', 'cliente', '--party', dir.cliente);
  inv(ARB, 'El proveedor desiste de impugnar', 'desist', 'proveedor', '--party', dir.proveedor);
  inv(ARB, 'Se ejecuta el reparto', 'finalize', 'deployer');
}

// 5. Retiros y comprobación
const acreditado = {};
for (const r of ['cliente', 'proveedor', 'arbitro']) {
  acreditado[r] = Number(vista(ARB, 'claimable', '--who', dir[r])) / Number(XLM);
  if (acreditado[r] > 0) inv(ARB, `Retira ${r}`, 'withdraw', r, '--who', dir[r]);
}
if (caso !== 'laudo') {
  inv(ARB, 'El cliente recupera su medio honorario', 'withdraw_fees', 'cliente', '--party', dir.cliente);
  inv(ARB, 'El proveedor recupera su medio honorario', 'withdraw_fees', 'proveedor', '--party', dir.proveedor);
}
const saldo = (id) => Number(vista(token, 'balance', '--id', id)) / Number(XLM);
const final = { estado: vista(ARB, 'get_state').state, acreditado_xlm: acreditado, queda_en_escrow: saldo(ESC), queda_en_arbitro: saldo(ARB) };
console.log(final);

const fEv = new URL('../evidencia-testnet.json', import.meta.url);
const ev = existsSync(fEv) ? JSON.parse(readFileSync(fEv, 'utf8')) : {};
ev[caso] = { fecha: new Date().toISOString(), contratos: { arbitro: ARB, mandatario: MAN, escrow_tw: ESC }, cuentas: dir, final, pasos };
writeFileSync(fEv, JSON.stringify(ev, null, 2) + '\n');
