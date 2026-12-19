// Todo lo que toca la red. Solo testnet, salvo la lectura de precios de Reflector en mainnet (sin firmar nada).
const S = globalThis.StellarSdk;

export const RPC = 'https://soroban-testnet.stellar.org';
export const NET = S.Networks.TESTNET;
export const XLM = 10_000_000n;
const FRIENDBOT = 'https://friendbot.stellar.org';

// Código ya publicado en testnet. Si testnet se reinicia, hay que subirlo de nuevo con demo-testnet.mjs.
const W = {
  tw: '7c3f7b2af92ad86092708b23babf80f9e1308d7f3ce18b703b9499192ecc934b',
  arbitro: '1c2d31d90d467d92b6df5b1ce59121e0929d5fd707478b1089b15f3ebda9553d',
  mandatario: '93ef3dffe67072a817dc8f1540af128e3ea2e4827b093bdd330b10c5c56375a6',
};
export const ROLES = ['deployer', 'cliente', 'proveedor', 'arbitro', 'sustituto', 'twfee'];
const H = 3600n;

const hex = (u) => [...u].map((b) => b.toString(16).padStart(2, '0')).join('');
const bytes = (h) => Uint8Array.from(h.match(/../g), (x) => parseInt(x, 16));
export async function sha(data) {
  const b = typeof data === 'string' ? new TextEncoder().encode(data) : data;
  return new Uint8Array(await crypto.subtle.digest('SHA-256', b));
}
export const toHex = hex;

// ---- cifrado de la entrega ----
export async function cifrar(texto) {
  const k = crypto.getRandomValues(new Uint8Array(32));
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const key = await crypto.subtle.importKey('raw', k, 'AES-GCM', false, ['encrypt']);
  const ct = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, new TextEncoder().encode(texto)));
  const archivo = new Uint8Array(12 + ct.length);
  archivo.set(iv);
  archivo.set(ct, 12);
  return { k, archivo };
}
export async function descifrar(archivo, k) {
  const key = await crypto.subtle.importKey('raw', Uint8Array.from(k), 'AES-GCM', false, ['decrypt']);
  return new TextDecoder().decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: archivo.slice(0, 12) }, key, archivo.slice(12)));
}

// ---- precio en pesos con Reflector (lectura en mainnet) ----
const MAINNET = ['https://mainnet.sorobanrpc.com', 'https://rpc.lightsail.network'];
const FX = 'CBKGPWGKSKZF52CFHMTRR23TBWTPMRDIYZ4O2P5VS65BMHYH4DXMCJZC';
const CEX = 'CAFJZQWSED6YAWZU3GWRTOCNPPCGBN32L7QV43XX5LZLFTK6JLN34DLN';
async function lastprice(server, id, simbolo) {
  const acc = new S.Account(S.Keypair.random().publicKey(), '0');
  const sym = S.xdr.ScVal.scvSymbol;
  const op = new S.Contract(id).call('lastprice', S.xdr.ScVal.scvVec([sym('Other'), sym(simbolo)]));
  const t = new S.TransactionBuilder(acc, { fee: '100', networkPassphrase: S.Networks.PUBLIC }).addOperation(op).setTimeout(30).build();
  const r = await server.simulateTransaction(t);
  if (r.error) throw new Error(r.error);
  const v = S.scValToNative(r.result.retval);
  if (!v || v.price <= 0n) throw new Error('sin precio');
  return v;
}
/** Precio de 1 XLM en CLP. Ambas series tienen 14 decimales, así que el cociente no necesita escala. */
export async function precioXlmClp() {
  for (const u of MAINNET) {
    try {
      const s = new S.rpc.Server(u);
      const [clp, xlm] = await Promise.all([lastprice(s, FX, 'CLP'), lastprice(s, CEX, 'XLM')]);
      const hora = Number(clp.timestamp < xlm.timestamp ? clp.timestamp : xlm.timestamp);
      if (Date.now() / 1000 - hora > 3600) throw new Error('precio antiguo');
      return { clpPorXlm: Number(xlm.price) / Number(clp.price), hora };
    } catch { /* siguiente servidor */ }
  }
  return null;
}

// ---- caso ----
/** El SDK no lanza error si la transacción entró a un bloque y falló. Devuelve su hash solo si tuvo éxito. */
function confirmada(r) {
  const x = r.getTransactionResponse;
  if (x?.status !== 'SUCCESS') throw new Error(`transacción ${x?.status ?? 'sin respuesta'}`);
  return x.txHash;
}
export class Caso {
  constructor(montoStroops, alRegistrar) {
    this.monto = montoStroops;
    this.registrar = alRegistrar; // ({paso, rol, tx} | {paso, rol, rechazo})
    this.kp = Object.fromEntries(ROLES.map((r) => [r, S.Keypair.random()]));
    this.dir = Object.fromEntries(ROLES.map((r) => [r, this.kp[r].publicKey()]));
    this.token = S.Asset.native().contractId(NET);
    this.clientes = {};
  }
  opciones(rol) {
    const firma = S.contract.basicNodeSigner(this.kp[rol], NET);
    return { rpcUrl: RPC, networkPassphrase: NET, publicKey: this.dir[rol], ...firma };
  }
  async contrato(id, rol) {
    const clave = id + rol;
    this.clientes[clave] ??= await S.contract.Client.from({ contractId: id, ...this.opciones(rol) });
    return this.clientes[clave];
  }
  async enviar(paso, rol, id, fn, args = {}) {
    const c = await this.contrato(id, rol);
    const t = await c[fn](args);
    const r = await t.signAndSend();
    this.registrar({ paso, rol, tx: confirmada(r) });
    return r;
  }
  async desplegar(paso, wasm, args) {
    const t = await S.contract.Client.deploy(args, { ...this.opciones('deployer'), wasmHash: wasm, format: 'hex' });
    const r = await t.signAndSend();
    this.registrar({ paso, rol: 'deployer', tx: confirmada(r) });
    return r.result.options.contractId;
  }
  /** Comprueba que el contrato rechaza una acción indebida. Solo simula: no envía nada. */
  async rechazado(paso, rol, fn, args = {}) {
    const t = await (await this.contrato(this.arb, rol))[fn](args);
    const detalle = t.simulation.error?.match(/#(\d+)/)?.[1];
    if (!detalle) return false;
    this.registrar({ paso, rol, rechazo: detalle });
    return true;
  }

  /** Datos para retomar el caso tras recargar. Incluye claves de cuentas desechables de testnet. */
  exportar() {
    const h = (u) => u && hex(u);
    return {
      monto: String(this.monto), claves: Object.fromEntries(ROLES.map((r) => [r, this.kp[r].secret()])),
      esc: this.esc, arb: this.arb, k: h(this.k), archivo: h(this.archivo), raiz: h(this.raiz),
    };
  }
  importar(d) {
    for (const r of ROLES) {
      this.kp[r] = S.Keypair.fromSecret(d.claves[r]);
      this.dir[r] = this.kp[r].publicKey();
    }
    Object.assign(this, { esc: d.esc, arb: d.arb, activo: true });
    for (const c of ['k', 'archivo', 'raiz']) if (d[c]) this[c] = bytes(d[c]);
  }
  /** Friendbot financia una cuenta y esa cuenta crea las demás: una sola petición por visita. */
  async fondear() {
    for (let i = 0; ; i++) {
      const x = await fetch(`${FRIENDBOT}?addr=${this.dir.deployer}`).catch(() => null);
      if (x?.ok) break;
      if (i === 3) throw new Error('friendbot');
      await new Promise((ok) => setTimeout(ok, 1500 * (i + 1)));
    }
    const server = new S.rpc.Server(RPC);
    const t = new S.TransactionBuilder(await server.getAccount(this.dir.deployer), { fee: '10000', networkPassphrase: NET });
    for (const r of ROLES.slice(1)) t.addOperation(S.Operation.createAccount({ destination: this.dir[r], startingBalance: '1500' }));
    const tx = t.setTimeout(60).build();
    tx.sign(this.kp.deployer);
    const { hash } = await server.sendTransaction(tx);
    const f = await server.pollTransaction(hash, { attempts: 30 });
    if (f.status !== 'SUCCESS') throw new Error('cuentas');
  }

  async preparar(descripcion, condiciones, entregaCorta = false) {
    await this.fondear();
    this.esc = await this.desplegar('escrow', W.tw, null);
    const hitos = S.xdr.ScVal.scvVec([S.xdr.ScVal.scvString(descripcion)]);
    const min = 60n;
    this.honorario = 10n * XLM;
    this.arb = await this.desplegar('arbitro', W.arbitro, {
      c: {
        escrow: this.esc, escrow_wasm: bytes(W.tw), mandatario_wasm: bytes(W.mandatario),
        tw_fee: this.dir.twfee, token: this.token, client: this.dir.cliente, provider: this.dir.proveedor,
        arbiter: this.dir.arbitro, substitute: this.dir.sustituto,
        terms_hash: await sha(condiciones), fee_amount: this.honorario, min_bond: XLM, bond_return_bps: 5000,
        amount: this.monto, milestones_hash: await sha(Uint8Array.from(hitos.toXDR())),
        dur: {
          activation: H, delivery: entregaCorta ? min : H, review: min, reveal_grace: H,
          integrity: min, negotiation: min, arbiter: H, substitute: H, finalize_wait: H,
        },
      },
    });
    const man = (await (await this.contrato(this.arb, 'deployer')).mandatario()).result;
    const e = {
      amount: this.monto, description: descripcion, engagement_id: 'demo-web',
      flags: { disputed: false, released: false, resolved: false },
      milestones: [{ approved: false, description: descripcion, evidence: '', status: 'pendiente' }],
      platform_fee: 0, receiver_memo: 0,
      roles: {
        approver: man, service_provider: man, platform: man,
        release_signer: this.arb, dispute_resolver: this.arb, receiver: this.arb,
      },
      title: 'Demo', trustline: { address: this.token },
    };
    // Cuentas distintas: pueden ir en paralelo
    await Promise.all([
      this.enviar('inicializar', 'deployer', this.esc, 'initialize_escrow', { escrow_properties: e }),
      this.enviar('acepta', 'arbitro', this.arb, 'accept_appointment', { who: this.dir.arbitro }),
      this.enviar('acepta', 'sustituto', this.arb, 'accept_appointment', { who: this.dir.sustituto }),
      this.enviar('honorario', 'cliente', this.arb, 'deposit_fees', { party: this.dir.cliente }),
      this.enviar('honorario', 'proveedor', this.arb, 'deposit_fees', { party: this.dir.proveedor }),
    ]);
    await this.enviar('deposita', 'cliente', this.esc, 'fund_escrow', { signer: this.dir.cliente, expected_escrow: e, amount: this.monto });
    await this.enviar('activa', 'deployer', this.arb, 'activate');
    this.activo = true;
  }

  async estado() {
    const s = (await (await this.contrato(this.arb, 'deployer')).get_state()).result;
    return { ...s, nombre: s.state.tag, plazo: Number(s.deadline) };
  }
  /** Si ya hay una llave (recarga a mitad de la entrega), la reutiliza: su huella puede estar en camino. */
  async entregar(texto, guardar) {
    if (!this.k) {
      Object.assign(this, await cifrar(texto));
      this.raiz = await sha(this.archivo);
      guardar?.(); // la llave queda a salvo antes de comprometer su huella en la red
    }
    await this.enviar('entrega', 'proveedor', this.arb, 'commit_delivery', { root: this.raiz, hk: await sha(this.k) });
  }
  async objetar(motivo) {
    return this.enviar('objeta', 'cliente', this.arb, 'object', { client: this.dir.cliente, items_hash: await sha(motivo) });
  }
  aprobar() {
    return this.enviar('aprueba', 'cliente', this.arb, 'approve_early', { client: this.dir.cliente });
  }
  revelar() {
    return this.enviar('revela', 'proveedor', this.arb, 'reveal_key', { k: this.k });
  }
  ejecutar() {
    return this.enviar('paga', 'proveedor', this.arb, 'execute');
  }
  async fallar(clienteBps, laudo) {
    this.laudoHash = await sha(laudo);
    return this.enviar('falla', 'arbitro', this.arb, 'rule', { who: this.dir.arbitro, client_bps: clienteBps, award_hash: this.laudoHash });
  }
  async cerrarLaudo() {
    await Promise.all(['cliente', 'proveedor'].map((r) => this.enviar('desiste', r, this.arb, 'desist', { party: this.dir[r] })));
    await this.enviar('reparte', 'deployer', this.arb, 'finalize');
  }
  /** Vencido un plazo, cualquiera puede pedir la devolución; el dinero solo puede ir al cliente. */
  reembolsar() {
    return this.enviar('reembolsa', 'deployer', this.arb, 'refund');
  }
  /** Lo acreditado por el contrato a cada uno, en stroops. */
  async saldos() {
    const c = await this.contrato(this.arb, 'deployer');
    const leer = async (r) => [r, (await c.claimable({ who: this.dir[r] })).result];
    return Object.fromEntries(await Promise.all(['cliente', 'proveedor', 'arbitro'].map(leer)));
  }
  /** Cada uno retira lo suyo y, si nadie falló, su mitad del honorario. Se puede repetir sin efecto doble. */
  async retirar() {
    const s = await this.estado();
    const saldos = await this.saldos();
    await Promise.all(Object.keys(saldos).map(async (r) => {
      if (saldos[r] > 0n) await this.enviar('retira', r, this.arb, 'withdraw', { who: this.dir[r] });
      if ((r === 'cliente' ? s.client_fee : r === 'proveedor' ? s.provider_fee : 0n) > 0n) await this.enviar('devuelve', r, this.arb, 'withdraw_fees', { party: this.dir[r] });
    }));
  }
  async leerEntrega() {
    const s = await this.estado();
    return s.key ? descifrar(this.archivo, s.key) : null;
  }
}
