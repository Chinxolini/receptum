#![no_std]
#![cfg_attr(feature = "mandatario", allow(dead_code, unused_imports))]
//! Árbitro v0.6: adaptador con máquina de estados sobre un escrow single-release de Trustless Work.
//! Desde la v0.6 la entrega abre la revisión sin acuse. Código propio; prototipo sin auditar.
//!
//! Disposición de roles en TW exigida por `activate`: approver = service_provider = platform = Mandatario;
//! release_signer = dispute_resolver = receiver = Árbitro; platform_fee = 0. Ningún humano tiene rol en TW.
//! El Árbitro despliega su propio Mandatario en el constructor y verifica el código del escrow al activar.
//! Pagos "pull": todo lo que sale de TW entra al Árbitro, que acredita saldos; cada uno retira con `withdraw`.
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, panic_with_error, token, Address, Bytes,
    BytesN, ContractExecutable, Env, Executable, Map, String, Vec, I256, xdr::ToXdr,
};

mod tw {
    soroban_sdk::contractimport!(file = "../tw/target/wasm32v1-none/release/escrow.wasm");
}

pub const BPS: u32 = 10_000;
#[cfg(not(feature = "demo"))]
pub const MIN_DUR: u64 = 3_600;
#[cfg(feature = "demo")]
pub const MIN_DUR: u64 = 60;
pub const MAX_DUR: u64 = 365 * 86_400;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Err {
    BadState = 1,
    DeadlinePassed = 2,
    DeadlineNotReached = 3,
    NotAllowed = 4,
    WrongKey = 6,
    NotReady = 7,
    BadEscrow = 8,
    BadSplit = 9,
    FeesPaid = 10,
    NothingToWithdraw = 11,
    BadConfig = 12,
    BadBond = 13,
}

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Creado,
    Fondeado,
    EnRevision,
    LlaveRequerida,
    Integridad,
    Negociacion,
    Arbitraje,
    Sustituto,
    Laudado,
    Pagado,
    Reembolsado,
}

/// Duraciones en segundos; cada una entre MIN_DUR y MAX_DUR.
#[contracttype]
#[derive(Clone)]
pub struct Durations {
    /// Creado: plazo para activar (si vence, r1).
    pub activation: u64,
    /// Fondeado: plazo de entrega, contado desde la activación.
    pub delivery: u64,
    /// EnRevision: plazo del cliente para objetar, contado desde la entrega.
    pub review: u64,
    pub reveal_grace: u64,
    pub integrity: u64,
    pub negotiation: u64,
    pub arbiter: u64,
    pub substitute: u64,
    pub finalize_wait: u64,
}

#[contracttype]
#[derive(Clone)]
pub struct Cfg {
    pub escrow: Address,
    /// Hash del wasm de TW auditado; `activate` exige que el escrow lo ejecute.
    pub escrow_wasm: BytesN<32>,
    /// Hash del wasm del Mandatario que el constructor despliega.
    pub mandatario_wasm: BytesN<32>,
    /// Destino de la comisión de TW: fijo aquí (TW no lo valida).
    pub tw_fee: Address,
    pub token: Address,
    pub client: Address,
    pub provider: Address,
    pub arbiter: Address,
    pub substitute: Address,
    pub terms_hash: BytesN<32>,
    /// Honorario arbitral total; cada parte deposita la mitad.
    pub fee_amount: i128,
    /// Fianza mínima del reclamo de integridad.
    pub min_bond: i128,
    /// La fianza vuelve al cliente solo si el laudo le da al menos esta parte (bps); si no, va al proveedor.
    pub bond_return_bps: u32,
    /// Monto pactado: `activate` exige que el escrow de TW tenga exactamente este `amount`.
    pub amount: i128,
    /// sha256 del XDR del Vec de descripciones de los hitos (ver `milestones_hash`).
    pub milestones_hash: BytesN<32>,
    pub dur: Durations,
}

#[contracttype]
#[derive(Clone)]
pub struct St {
    pub state: State,
    /// Plazo del estado actual (timestamp absoluto).
    pub deadline: u64,
    pub arbiter_ok: bool,
    pub substitute_ok: bool,
    pub client_fee: i128,
    pub provider_fee: i128,
    pub fees_paid: bool,
    pub root: Option<BytesN<32>>,
    pub hk: Option<BytesN<32>>,
    pub key: Option<Bytes>,
    pub items_hash: Option<BytesN<32>>,
    pub claim_block: Option<u32>,
    pub bond: i128,
    pub client_bps: u32,
    pub award_hash: Option<BytesN<32>>,
    pub ruled_by: Option<Address>,
    pub client_desisted: bool,
    pub provider_desisted: bool,
    /// Laudado sin K revelada: plazo para que el proveedor la revele (si no, su parte va al cliente).
    pub key_deadline: u64,
}

#[contracttype]
#[derive(Clone)]
pub enum K {
    Cfg,
    St,
    Man,
    Claim(Address),
}

fn bump(e: &Env) {
    let max = e.storage().max_ttl();
    e.storage().instance().extend_ttl(max / 2, max);
}
fn cfg(e: &Env) -> Cfg {
    bump(e);
    e.storage().instance().get(&K::Cfg).unwrap()
}
fn man(e: &Env) -> Address {
    e.storage().instance().get(&K::Man).unwrap()
}
fn now(e: &Env) -> u64 {
    e.ledger().timestamp()
}
fn fail(e: &Env, x: Err) -> ! {
    panic_with_error!(e, x)
}

/// Transiciones por vencimiento sin transacción (silencio). Cada plazo nuevo parte del anterior.
fn load(e: &Env, c: &Cfg) -> St {
    let mut s: St = e.storage().instance().get(&K::St).unwrap();
    let t = now(e);
    loop {
        match s.state {
            State::EnRevision if t >= s.deadline => {
                s.state = State::LlaveRequerida;
                s.deadline += c.dur.reveal_grace;
            }
            State::Negociacion if t >= s.deadline => {
                s.state = State::Arbitraje;
                s.deadline += c.dur.arbiter;
            }
            State::Arbitraje if t >= s.deadline => {
                s.state = State::Sustituto;
                s.deadline += c.dur.substitute;
            }
            _ => break,
        }
    }
    s
}
fn save(e: &Env, s: &St) {
    e.storage().instance().set(&K::St, s);
}
fn expect(e: &Env, s: &St, st: State) {
    if s.state != st {
        fail(e, Err::BadState);
    }
}
fn before(e: &Env, s: &St) {
    if now(e) >= s.deadline {
        fail(e, Err::DeadlinePassed);
    }
}
fn is_party(c: &Cfg, a: &Address) -> bool {
    *a == c.client || *a == c.provider
}
fn tok(e: &Env, c: &Cfg) -> token::Client<'static> {
    token::Client::new(e, &c.token)
}
/// Huella de los hitos pactados: sha256 del XDR del Vec de descripciones.
pub fn milestones_hash(e: &Env, descriptions: Vec<String>) -> BytesN<32> {
    e.crypto().sha256(&descriptions.to_xdr(e)).into()
}

/// a * b / d sin desbordar (producto en I256); a, b >= 0, d > 0 y resultado <= a o b.
fn mul_div(e: &Env, a: i128, b: i128, d: i128) -> i128 {
    I256::from_i128(e, a).mul(&I256::from_i128(e, b)).div(&I256::from_i128(e, d)).to_i128().unwrap()
}

fn credit(e: &Env, who: &Address, amt: i128) {
    if amt > 0 {
        let k = K::Claim(who.clone());
        let cur: i128 = e.storage().instance().get(&k).unwrap_or(0);
        e.storage().instance().set(&k, &(cur + amt));
    }
}

/// Saca todo el saldo de TW hacia el Árbitro. Con `release`, intenta primero la vía normal (aprobar hitos y
/// release_funds); si no está disponible (TW en disputa, hito inaprobable), usa disputa + resolve_dispute.
/// Lo que exceda el monto pactado se barre con withdraw_remaining_funds.
/// Devuelve (neto del monto pactado, neto del excedente).
fn drain(e: &Env, c: &Cfg, release: bool) -> (i128, i128) {
    let me = e.current_contract_address();
    let t = tok(e, c);
    let esc = tw::Client::new(e, &c.escrow);
    let st = esc.get_escrow();
    if st.trustline.address != c.token {
        fail(e, Err::BadEscrow);
    }
    let amount = st.amount;
    let pre = t.balance(&me);
    let mut done = st.flags.released || st.flags.resolved;
    if release && !done && !st.flags.disputed {
        let m = ManClient::new(e, &man(e));
        let mut ok = true;
        for i in 0..st.milestones.len() {
            if !st.milestones.get(i).unwrap().approved && !matches!(m.try_approve(&i), Ok(Ok(_))) {
                ok = false;
                break;
            }
        }
        done = ok && matches!(esc.try_release_funds(&me, &c.tw_fee), Ok(Ok(_)));
    }
    let mut main;
    let mut extra = 0;
    if done {
        main = t.balance(&me) - pre;
    } else {
        let bal = t.balance(&c.escrow);
        if bal <= 0 {
            return (0, 0);
        }
        if !esc.get_escrow().flags.disputed {
            ManClient::new(e, &man(e)).dispute();
        }
        let mut d = Map::new(e);
        d.set(me.clone(), bal);
        esc.resolve_dispute(&me, &c.tw_fee, &d);
        let net = t.balance(&me) - pre;
        main = net;
        if bal > amount {
            main = mul_div(e, net, amount, bal);
            extra = net - main;
        }
    }
    extra += sweep_rest(e, c);
    (main, extra)
}

/// Excedente que quede en TW tras liberar o resolver: al Árbitro. Devuelve el neto recibido.
fn sweep_rest(e: &Env, c: &Cfg) -> i128 {
    let me = e.current_contract_address();
    let t = tok(e, c);
    let rest = t.balance(&c.escrow);
    if rest <= 0 {
        return 0;
    }
    let esc = tw::Client::new(e, &c.escrow);
    let st = esc.get_escrow();
    if st.trustline.address != c.token {
        fail(e, Err::BadEscrow);
    }
    let f = st.flags;
    let pre = t.balance(&me);
    let mut d = Map::new(e);
    d.set(me.clone(), rest);
    if f.released || f.resolved {
        esc.withdraw_remaining_funds(&me, &c.tw_fee, &d);
    } else {
        // TW intacto (p. ej. fondeo que llegó tras un reembolso r1 con escrow vacío): disputa y resolución.
        if !f.disputed {
            ManClient::new(e, &man(e)).dispute();
        }
        esc.resolve_dispute(&me, &c.tw_fee, &d);
    }
    t.balance(&me) - pre
}

/// 100 % al proveedor; el excedente sobre el monto pactado, al cliente (quien lo puso).
fn pay_provider(e: &Env, c: &Cfg) {
    let (main, extra) = drain(e, c, true);
    credit(e, &c.provider, main);
    credit(e, &c.client, extra);
}

/// `client_bps` del monto pactado al cliente, el resto al proveedor; el excedente, al cliente.
fn pay_split(e: &Env, c: &Cfg, client_bps: u32) {
    let (main, extra) = drain(e, c, false);
    let to_client = mul_div(e, main, client_bps as i128, BPS as i128);
    credit(e, &c.client, to_client + extra);
    credit(e, &c.provider, main - to_client);
}

#[contract]
pub struct Arbitro;

// Dos contratos en un crate: en wasm cada uno se compila por separado (el feature `mandatario`
// compila el Mandatario); en los tests se compilan ambos.
#[cfg(any(test, not(feature = "mandatario")))]
#[contractimpl]
impl Arbitro {
    pub fn __constructor(e: Env, c: Cfg) {
        let d = &c.dur;
        let me = e.current_contract_address();
        let parties = [&c.client, &c.provider, &c.arbiter, &c.substitute, &c.tw_fee, &me];
        for i in 0..parties.len() {
            for j in (i + 1)..parties.len() {
                if parties[i] == parties[j] {
                    fail(&e, Err::BadConfig);
                }
            }
        }
        let durs = [
            d.activation, d.delivery, d.review, d.reveal_grace, d.integrity, d.negotiation,
            d.arbiter, d.substitute, d.finalize_wait,
        ];
        if c.fee_amount < 0 || c.min_bond <= 0 || c.amount <= 0 || c.bond_return_bps == 0 || c.bond_return_bps > BPS || durs.iter().any(|x| *x < MIN_DUR || *x > MAX_DUR) {
            fail(&e, Err::BadConfig);
        }
        let m = e
            .deployer()
            .with_current_contract(BytesN::from_array(&e, &[0u8; 32]))
            .deploy_contract(ContractExecutable::Wasm(c.mandatario_wasm.clone()), (me, c.escrow.clone()));
        e.storage().instance().set(&K::Man, &m);
        let s = St {
            state: State::Creado,
            deadline: now(&e) + d.activation,
            arbiter_ok: false,
            substitute_ok: false,
            client_fee: 0,
            provider_fee: 0,
            fees_paid: false,
            root: None,
            hk: None,
            key: None,
            items_hash: None,
            claim_block: None,
            bond: 0,
            client_bps: 0,
            award_hash: None,
            ruled_by: None,
            client_desisted: false,
            provider_desisted: false,
            key_deadline: 0,
        };
        e.storage().instance().set(&K::Cfg, &c);
        save(&e, &s);
        bump(&e);
    }

    // ---------- vistas ----------
    pub fn get_cfg(e: Env) -> Cfg {
        cfg(&e)
    }
    /// Dirección del Mandatario desplegado por este contrato (va en los roles de TW).
    pub fn mandatario(e: Env) -> Address {
        man(&e)
    }
    /// Estado efectivo (con las transiciones por silencio aplicadas), sin escribir.
    pub fn get_state(e: Env) -> St {
        let c = cfg(&e);
        load(&e, &c)
    }
    pub fn claimable(e: Env, who: Address) -> i128 {
        e.storage().instance().get(&K::Claim(who)).unwrap_or(0)
    }

    // ---------- Creado ----------
    pub fn accept_appointment(e: Env, who: Address) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Creado);
        if who == c.arbiter {
            s.arbiter_ok = true;
        } else if who == c.substitute {
            s.substitute_ok = true;
        } else {
            fail(&e, Err::NotAllowed);
        }
        who.require_auth();
        save(&e, &s);
    }

    pub fn deposit_fees(e: Env, party: Address) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Creado);
        party.require_auth();
        let half = c.fee_amount / 2;
        let amt = if party == c.client {
            if s.client_fee > 0 {
                fail(&e, Err::NotAllowed);
            }
            s.client_fee = c.fee_amount - half;
            s.client_fee
        } else if party == c.provider {
            if s.provider_fee > 0 {
                fail(&e, Err::NotAllowed);
            }
            s.provider_fee = half;
            half
        } else {
            fail(&e, Err::NotAllowed)
        };
        save(&e, &s);
        if amt > 0 {
            tok(&e, &c).transfer(&party, &e.current_contract_address(), &amt);
        }
    }

    /// Devuelve la mitad del honorario. Solo en Creado, o al terminar sin que se haya pagado al árbitro.
    pub fn withdraw_fees(e: Env, party: Address) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        let terminal = matches!(s.state, State::Pagado | State::Reembolsado);
        if !(s.state == State::Creado || terminal) {
            fail(&e, Err::BadState);
        }
        if s.fees_paid {
            fail(&e, Err::FeesPaid);
        }
        party.require_auth();
        let amt = if party == c.client {
            let a = s.client_fee;
            s.client_fee = 0;
            a
        } else if party == c.provider {
            let a = s.provider_fee;
            s.provider_fee = 0;
            a
        } else {
            fail(&e, Err::NotAllowed)
        };
        if amt <= 0 {
            fail(&e, Err::NothingToWithdraw);
        }
        save(&e, &s);
        tok(&e, &c).transfer(&e.current_contract_address(), &party, &amt);
    }

    /// Retira el saldo acreditado (pagos, honorario del árbitro, fianzas). Cada uno retira lo suyo,
    /// así una cuenta que no puede recibir no bloquea a las demás.
    pub fn withdraw(e: Env, who: Address) {
        bump(&e);
        who.require_auth();
        let k = K::Claim(who.clone());
        let amt: i128 = e.storage().instance().get(&k).unwrap_or(0);
        if amt <= 0 {
            fail(&e, Err::NothingToWithdraw);
        }
        e.storage().instance().set(&k, &0i128);
        let c = cfg(&e);
        tok(&e, &c).transfer(&e.current_contract_address(), &who, &amt);
    }

    /// Cualquiera, ya terminado: barre lo que alguien haya enviado al escrow de TW después y lo acredita al cliente.
    pub fn sweep(e: Env) {
        let c = cfg(&e);
        let s = load(&e, &c);
        if !matches!(s.state, State::Pagado | State::Reembolsado) {
            fail(&e, Err::BadState);
        }
        let got = sweep_rest(&e, &c);
        if got <= 0 {
            fail(&e, Err::NothingToWithdraw);
        }
        credit(&e, &c.client, got);
    }

    /// Cualquiera. Creado → Fondeado si los nombramientos están aceptados, el honorario depositado y el
    /// escrow de TW corre el código auditado, con la disposición de roles exigida y al menos el monto.
    pub fn activate(e: Env) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Creado);
        before(&e, &s);
        let half = c.fee_amount / 2;
        if !s.arbiter_ok || !s.substitute_ok || s.client_fee != c.fee_amount - half || s.provider_fee != half {
            fail(&e, Err::NotReady);
        }
        if c.escrow.executable() != Some(Executable::Wasm(c.escrow_wasm.clone())) {
            fail(&e, Err::BadEscrow);
        }
        let me = e.current_contract_address();
        let m = man(&e);
        let esc = tw::Client::new(&e, &c.escrow).get_escrow();
        let mut descs = Vec::new(&e);
        for x in esc.milestones.iter() {
            descs.push_back(x.description);
        }
        let r = &esc.roles;
        let ok = r.approver == m
            && r.service_provider == m
            && r.platform == m
            && r.release_signer == me
            && r.dispute_resolver == me
            && r.receiver == me
            && esc.platform_fee == 0
            && esc.trustline.address == c.token
            && !esc.flags.disputed
            && !esc.flags.released
            && !esc.flags.resolved
            && esc.milestones.len() > 0
            && esc.milestones.iter().all(|x| !x.status.is_empty())
            && esc.amount == c.amount
            && milestones_hash(&e, descs) == c.milestones_hash
            && tok(&e, &c).balance(&c.escrow) >= esc.amount;
        if !ok {
            fail(&e, Err::BadEscrow);
        }
        s.state = State::Fondeado;
        s.deadline = now(&e) + c.dur.delivery;
        save(&e, &s);
    }

    // ---------- entrega y revisión ----------
    /// Una sola entrega: solo desde Fondeado y antes del plazo de entrega. Abre la revisión sin acuse de nadie:
    /// el contrato no comprueba que el cliente recibió el archivo; si no lo recibió, debe objetar dentro del plazo.
    pub fn commit_delivery(e: Env, root: BytesN<32>, hk: BytesN<32>) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Fondeado);
        before(&e, &s);
        c.provider.require_auth();
        s.root = Some(root);
        s.hk = Some(hk);
        s.state = State::EnRevision;
        s.deadline = now(&e) + c.dur.review;
        save(&e, &s);
    }

    pub fn approve_early(e: Env, client: Address) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::EnRevision);
        if client != c.client {
            fail(&e, Err::NotAllowed);
        }
        client.require_auth();
        s.state = State::LlaveRequerida;
        s.deadline = now(&e) + c.dur.reveal_grace;
        save(&e, &s);
    }

    pub fn object(e: Env, client: Address, items_hash: BytesN<32>) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::EnRevision); // tras el plazo, `load` ya la pasó a LlaveRequerida
        if client != c.client {
            fail(&e, Err::NotAllowed);
        }
        client.require_auth();
        s.items_hash = Some(items_hash);
        s.state = State::Negociacion;
        s.deadline = now(&e) + c.dur.negotiation;
        save(&e, &s);
    }

    /// Falla G: sin firma y sin llamadas externas. Solo falla por estado/plazo o hash distinto,
    /// y en LlaveRequerida nadie más puede cambiar el estado antes del plazo.
    /// También en Laudado, si K no se reveló antes (vía objeción) y el proveedor quiere cobrar su parte.
    pub fn reveal_key(e: Env, k: Bytes) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        let laudado = s.state == State::Laudado;
        if laudado {
            if s.key.is_some() || now(&e) >= s.key_deadline {
                fail(&e, Err::DeadlinePassed);
            }
        } else {
            expect(&e, &s, State::LlaveRequerida);
            before(&e, &s); // tras la gracia corre r2; sin esto, reveal y refund competirían
        }
        let h: BytesN<32> = e.crypto().sha256(&k).into();
        if s.hk != Some(h) {
            fail(&e, Err::WrongKey);
        }
        s.key = Some(k);
        if !laudado {
            s.state = State::Integridad;
            s.deadline = now(&e) + c.dur.integrity;
        }
        save(&e, &s);
    }

    /// Cualquiera, tras la ventana de integridad sin reclamo.
    pub fn execute(e: Env) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Integridad);
        if now(&e) < s.deadline {
            fail(&e, Err::DeadlineNotReached);
        }
        s.state = State::Pagado; // antes de las llamadas externas (falla L)
        save(&e, &s);
        pay_provider(&e, &c);
    }

    /// El cliente reclama que el bloque `block_index` no calza con su hoja; deja fianza >= min_bond.
    pub fn integrity_claim(e: Env, client: Address, block_index: u32, bond: i128) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Integridad);
        before(&e, &s);
        if client != c.client {
            fail(&e, Err::NotAllowed);
        }
        if bond < c.min_bond {
            fail(&e, Err::BadBond);
        }
        client.require_auth();
        s.claim_block = Some(block_index);
        s.bond = bond;
        s.state = State::Arbitraje;
        s.deadline = now(&e) + c.dur.arbiter;
        save(&e, &s);
        tok(&e, &c).transfer(&client, &e.current_contract_address(), &bond);
    }

    // ---------- negociación y arbitraje ----------
    /// Transacción con ambas firmas.
    pub fn settle(e: Env, client_bps: u32) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Negociacion);
        if client_bps > BPS {
            fail(&e, Err::BadSplit);
        }
        c.client.require_auth();
        c.provider.require_auth();
        s.client_bps = client_bps;
        s.state = State::Pagado;
        save(&e, &s);
        pay_split(&e, &c, client_bps);
    }

    /// Árbitro en su ventana, o sustituto en la suya. Se le acredita el honorario al fallar.
    pub fn rule(e: Env, who: Address, client_bps: u32, award_hash: BytesN<32>) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        let turn = (s.state == State::Arbitraje && who == c.arbiter)
            || (s.state == State::Sustituto && who == c.substitute);
        if !turn {
            fail(&e, Err::NotAllowed);
        }
        before(&e, &s); // Sustituto no vence solo: tras su plazo solo cabe refund (r3)
        if client_bps > BPS {
            fail(&e, Err::BadSplit);
        }
        who.require_auth();
        let fee = s.client_fee + s.provider_fee;
        let bond = s.bond;
        s.client_bps = client_bps;
        s.award_hash = Some(award_hash);
        s.ruled_by = Some(who.clone());
        s.fees_paid = true;
        s.client_fee = 0;
        s.provider_fee = 0;
        s.bond = 0;
        s.state = State::Laudado;
        s.deadline = now(&e) + c.dur.finalize_wait;
        s.key_deadline = now(&e) + c.dur.reveal_grace;
        save(&e, &s);
        credit(&e, &who, fee);
        // Fianza del reclamo de integridad: vuelve al cliente si el laudo le da al menos bond_return_bps.
        credit(&e, if client_bps >= c.bond_return_bps { &c.client } else { &c.provider }, bond);
    }

    /// Renuncia a impugnar. Basta con que desistan las partes con resultado adverso.
    pub fn desist(e: Env, party: Address) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Laudado);
        if !is_party(&c, &party) {
            fail(&e, Err::NotAllowed);
        }
        party.require_auth();
        if party == c.client {
            s.client_desisted = true;
        } else {
            s.provider_desisted = true;
        }
        save(&e, &s);
    }

    pub fn finalize(e: Env) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        expect(&e, &s, State::Laudado);
        let client_adverse = s.client_bps < BPS;
        let provider_adverse = s.client_bps > 0;
        let desisted =
            (!client_adverse || s.client_desisted) && (!provider_adverse || s.provider_desisted);
        if now(&e) < s.deadline && !desisted {
            fail(&e, Err::DeadlineNotReached);
        }
        // El proveedor no cobra sin entregar K: si el laudo le da algo y K no se reveló, se espera el plazo
        // de la llave; vencido sin K, todo al cliente.
        if s.client_bps < BPS && s.key.is_none() {
            if now(&e) < s.key_deadline {
                fail(&e, Err::NotReady);
            }
            s.client_bps = BPS;
        }
        s.state = State::Pagado;
        save(&e, &s);
        pay_split(&e, &c, s.client_bps);
    }

    /// Cualquiera, solo en:
    /// r1: sin activar (Creado) o sin entrega (Fondeado) al vencer su plazo → 100 % cliente;
    /// r2: LlaveRequerida vencida sin revelar K → 100 % cliente;
    /// r3: Sustituto vencido sin laudo → 100 % cliente si K no se reveló; si el cliente ya tiene K (reclamo de
    ///     integridad no resuelto), 100 % al proveedor: el reclamante no probó. La fianza vuelve al cliente.
    pub fn refund(e: Env) {
        let c = cfg(&e);
        let mut s = load(&e, &c);
        let ok_state = matches!(
            s.state,
            State::Creado | State::Fondeado | State::LlaveRequerida | State::Sustituto
        );
        if !ok_state {
            fail(&e, Err::BadState);
        }
        if now(&e) < s.deadline {
            fail(&e, Err::DeadlineNotReached);
        }
        let bps = if s.state == State::Sustituto && s.key.is_some() { 0 } else { BPS };
        let bond = s.bond;
        s.bond = 0;
        s.client_bps = bps;
        s.state = State::Reembolsado;
        save(&e, &s);
        credit(&e, &c.client, bond);
        pay_split(&e, &c, bps);
    }
}

/// Interfaz del Mandatario que usa el Árbitro (disponible aunque se compile solo uno de los dos).
#[soroban_sdk::contractclient(name = "ManClient")]
pub trait ManI {
    fn boss(e: Env) -> Address;
    fn escrow(e: Env) -> Address;
    fn approve(e: Env, idx: u32);
    fn dispute(e: Env);
}

/// Tiene los roles approver/service_provider/platform en TW. Solo obedece al Árbitro que lo desplegó.
#[contract]
pub struct Mandatario;

#[contracttype]
#[derive(Clone)]
pub enum MK {
    Boss,
    Escrow,
}

#[cfg(any(test, feature = "mandatario"))]
fn boss_escrow(e: &Env) -> tw::Client<'_> {
    bump(e);
    let boss: Address = e.storage().instance().get(&MK::Boss).unwrap();
    boss.require_auth();
    let esc: Address = e.storage().instance().get(&MK::Escrow).unwrap();
    tw::Client::new(e, &esc)
}

#[cfg(any(test, feature = "mandatario"))]
#[contractimpl]
impl Mandatario {
    pub fn __constructor(e: Env, boss: Address, escrow: Address) {
        e.storage().instance().set(&MK::Boss, &boss);
        e.storage().instance().set(&MK::Escrow, &escrow);
        bump(&e);
    }
    pub fn boss(e: Env) -> Address {
        e.storage().instance().get(&MK::Boss).unwrap()
    }
    pub fn escrow(e: Env) -> Address {
        e.storage().instance().get(&MK::Escrow).unwrap()
    }
    pub fn approve(e: Env, idx: u32) {
        boss_escrow(&e).approve_milestone(&idx, &e.current_contract_address());
    }
    pub fn dispute(e: Env) {
        boss_escrow(&e).dispute_escrow(&e.current_contract_address());
    }
}

#[cfg(test)]
mod test;
