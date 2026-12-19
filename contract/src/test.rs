extern crate std;
use super::*;
use soroban_sdk::testutils::{Address as _, Ledger, MockAuth, MockAuthInvoke};
use soroban_sdk::{token, vec, IntoVal, String, Val, Vec};

const AMT: i128 = 10_000;
const FEE: i128 = 1_000;
const HALF: i128 = 500;
const BOND: i128 = 200;
const MIN_BOND: i128 = 100;
const DAY: u64 = 86_400;
const ACT: u64 = 7 * DAY;
const DELIVERY: u64 = 7 * DAY;
const REVIEW: u64 = 14 * DAY;
const GRACE: u64 = 7 * DAY;
const INTEGRITY: u64 = 3 * DAY;
const NEG: u64 = 5 * DAY;
const ARB: u64 = 30 * DAY;
const SUB: u64 = 30 * DAY;
const FINAL: u64 = 21 * DAY;
/// TW cobra 0,3 %; platform_fee = 0.
const NET: i128 = 9_970;

struct S<'a> {
    e: Env,
    esc: tw::Client<'a>,
    arb: ArbitroClient<'a>,
    man: Address,
    tok: token::Client<'a>,
    sac: Address,
    client: Address,
    provider: Address,
    arbiter: Address,
    substitute: Address,
    twfee: Address,
}

/// Variantes de montaje para las pruebas de la revisión independiente.
struct Opts {
    platform_fee: u32,
    status: &'static str,
    wrong_escrow_wasm: bool,
    /// Si se da, registra este Mandatario impostor y lo pone en los roles de TW.
    fake_man: Option<fn(&Env, &Address, &Address) -> Address>,
}
const STD: Opts = Opts { platform_fee: 0, status: "pending", wrong_escrow_wasm: false, fake_man: None };

fn setup<'a>() -> S<'a> {
    setup_opts(STD)
}

fn setup_with<'a>(platform_fee: u32) -> S<'a> {
    setup_opts(Opts { platform_fee, ..STD })
}

fn setup_opts<'a>(o: Opts) -> S<'a> {
    let e = Env::default();
    e.mock_all_auths(); // SOLO para el montaje (mint, initialize_escrow, fund_escrow de TW)
    let client = Address::generate(&e);
    let provider = Address::generate(&e);
    let arbiter = Address::generate(&e);
    let substitute = Address::generate(&e);
    let twfee = Address::generate(&e);
    let admin = Address::generate(&e);

    let esc_id = e.register(tw::WASM, ());
    let escrow_wasm = if o.wrong_escrow_wasm {
        BytesN::from_array(&e, &[0xEE; 32])
    } else {
        e.deployer().upload_contract_wasm(tw::WASM)
    };
    let mandatario_wasm = e.upload(Mandatario);
    let sac = e.register_stellar_asset_contract_v2(admin);
    sac.issuer().set_flag(soroban_sdk::testutils::IssuerFlags::RevocableFlag); // como USDC
    let tok = token::Client::new(&e, &sac.address());
    let mint = token::StellarAssetClient::new(&e, &sac.address());
    mint.mint(&client, &(AMT + HALF + BOND));
    mint.mint(&provider, &HALF);

    let cfg = Cfg {
        escrow: esc_id.clone(),
        escrow_wasm,
        mandatario_wasm,
        tw_fee: twfee.clone(),
        token: sac.address(),
        client: client.clone(),
        provider: provider.clone(),
        arbiter: arbiter.clone(),
        substitute: substitute.clone(),
        terms_hash: BytesN::from_array(&e, &[1u8; 32]),
        fee_amount: FEE,
        min_bond: MIN_BOND,
        bond_return_bps: 5_000,
        amount: AMT,
        milestones_hash: m0_hash(&e),
        dur: Durations {
            activation: ACT, delivery: DELIVERY, review: REVIEW, reveal_grace: GRACE,
            integrity: INTEGRITY, negotiation: NEG, arbiter: ARB, substitute: SUB, finalize_wait: FINAL,
        },
    };
    // El Árbitro despliega su Mandatario en el constructor; el escrow se inicializa después con esa dirección.
    let arb_id = e.register(Arbitro, (cfg,));
    let arb = ArbitroClient::new(&e, &arb_id);
    let real_man = arb.mandatario();
    let man = match o.fake_man {
        Some(f) => f(&e, &arb_id, &esc_id),
        None => real_man,
    };

    let esc = tw::Client::new(&e, &esc_id);
    let props = tw::Escrow {
        engagement_id: String::from_str(&e, "E1"),
        title: String::from_str(&e, "t"),
        description: String::from_str(&e, "d"),
        roles: tw::Roles {
            approver: man.clone(),
            service_provider: man.clone(),
            platform: man.clone(),
            release_signer: arb_id.clone(),
            dispute_resolver: arb_id.clone(),
            receiver: arb_id.clone(),
        },
        amount: AMT,
        platform_fee: o.platform_fee,
        milestones: vec![&e, tw::Milestone {
            description: String::from_str(&e, "m0"),
            status: String::from_str(&e, o.status),
            evidence: String::from_str(&e, ""),
            approved: false,
        }],
        flags: tw::Flags { disputed: false, released: false, resolved: false },
        trustline: tw::Trustline { address: sac.address() },
        receiver_memo: 0,
    };
    esc.initialize_escrow(&props);
    esc.fund_escrow(&client, &props, &AMT);

    // Desde aquí, autorización ESTRICTA: solo firmas explícitas con mock_auths.
    e.set_auths(&[]);
    S { e, esc, arb, man, tok, sac: sac.address(), client, provider, arbiter, substitute, twfee }
}

fn m0_hash(e: &Env) -> BytesN<32> {
    milestones_hash(e, vec![e, String::from_str(e, "m0")])
}

/// Lo que `who` tiene o puede retirar del Árbitro (pagos pull).
fn paid(s: &S, who: &Address) -> i128 {
    s.tok.balance(who) + s.arb.claimable(who)
}
fn withdraw_all(s: &S, who: &Address) {
    sign(s, who, "withdraw", (who.clone(),).into_val(&s.e));
    s.arb.withdraw(who);
}

// ---------- utilidades ----------

/// Una firma de nivel superior de `who` sobre arb.f(args), sin sub-invocaciones.
fn sign(s: &S, who: &Address, f: &str, args: Vec<Val>) {
    s.e.mock_auths(&[MockAuth {
        address: who,
        invoke: &MockAuthInvoke { contract: &s.arb.address, fn_name: f, args, sub_invokes: &[] },
    }]);
}

/// Firma de `who` sobre arb.f(args) que además autoriza token.transfer(who → Árbitro, amt).
fn sign_pay(s: &S, who: &Address, f: &str, args: Vec<Val>, amt: i128) {
    let targs: Vec<Val> = (who.clone(), s.arb.address.clone(), amt).into_val(&s.e);
    let sub = [MockAuthInvoke { contract: &s.tok.address, fn_name: "transfer", args: targs, sub_invokes: &[] }];
    s.e.mock_auths(&[MockAuth {
        address: who,
        invoke: &MockAuthInvoke { contract: &s.arb.address, fn_name: f, args, sub_invokes: &sub },
    }]);
}

fn warp(s: &S, secs: u64) {
    s.e.ledger().with_mut(|l| l.timestamp += secs);
}
fn state(s: &S) -> State {
    s.arb.get_state().state
}
fn deadline(s: &S) -> u64 {
    s.arb.get_state().deadline
}
fn warp_to(s: &S, t: u64) {
    s.e.ledger().with_mut(|l| l.timestamp = t);
}
fn key(s: &S) -> Bytes {
    Bytes::from_array(&s.e, &[9u8; 32])
}
fn hk(s: &S) -> BytesN<32> {
    s.e.crypto().sha256(&key(s)).into()
}
fn root(s: &S) -> BytesN<32> {
    BytesN::from_array(&s.e, &[7u8; 32])
}
fn h32(s: &S, b: u8) -> BytesN<32> {
    BytesN::from_array(&s.e, &[b; 32])
}

fn accept(s: &S, who: &Address) {
    sign(s, who, "accept_appointment", (who.clone(),).into_val(&s.e));
    s.arb.accept_appointment(who);
}
fn deposit(s: &S, who: &Address) {
    sign_pay(s, who, "deposit_fees", (who.clone(),).into_val(&s.e), HALF);
    s.arb.deposit_fees(who);
}
fn withdraw(s: &S, who: &Address) {
    sign(s, who, "withdraw_fees", (who.clone(),).into_val(&s.e));
    s.arb.withdraw_fees(who);
}
fn ready(s: &S) {
    accept(s, &s.arbiter);
    accept(s, &s.substitute);
    deposit(s, &s.client);
    deposit(s, &s.provider);
    s.arb.activate(); // sin firmas
    assert_eq!(state(s), State::Fondeado);
}
fn commit(s: &S) {
    sign(s, &s.provider, "commit_delivery", (root(s), hk(s)).into_val(&s.e));
    s.arb.commit_delivery(&root(s), &hk(s));
}
fn delivered(s: &S) {
    ready(s);
    commit(s);
}
fn reviewing(s: &S) {
    delivered(s);
    assert_eq!(state(s), State::EnRevision);
}
fn object(s: &S) {
    sign(s, &s.client, "object", (s.client.clone(), h32(s, 3)).into_val(&s.e));
    s.arb.object(&s.client, &h32(s, 3));
}
fn negotiating(s: &S) {
    reviewing(s);
    object(s);
    assert_eq!(state(s), State::Negociacion);
}
fn arbitration(s: &S) {
    negotiating(s);
    warp(s, NEG);
    assert_eq!(state(s), State::Arbitraje);
}
fn key_required(s: &S) {
    reviewing(s);
    warp(s, REVIEW);
    assert_eq!(state(s), State::LlaveRequerida);
}
fn integrity(s: &S) {
    key_required(s);
    s.arb.reveal_key(&key(s)); // sin firmas
    assert_eq!(state(s), State::Integridad);
}
fn rule_by(s: &S, who: &Address, bps: u32) {
    sign(s, who, "rule", (who.clone(), bps, h32(s, 5)).into_val(&s.e));
    s.arb.rule(who, &bps, &h32(s, 5));
}
fn desist(s: &S, who: &Address) {
    sign(s, who, "desist", (who.clone(),).into_val(&s.e));
    s.arb.desist(who);
}
fn settle_both(s: &S, bps: u32) {
    let args: Vec<Val> = (bps,).into_val(&s.e);
    let inv = MockAuthInvoke { contract: &s.arb.address, fn_name: "settle", args, sub_invokes: &[] };
    s.e.mock_auths(&[
        MockAuth { address: &s.client, invoke: &inv },
        MockAuth { address: &s.provider, invoke: &inv },
    ]);
    s.arb.settle(&bps);
}
/// Fuerza una disputa en TW por fuera del flujo (simula un rol de TW comprometido).
fn force_tw_dispute(s: &S) {
    // Invoca al Mandatario como si fuera el Árbitro (as_contract): mock_auths sobre una dirección de
    // contrato reemplazaría el contrato por una cuenta simulada.
    let man = s.man.clone();
    s.e.as_contract(&s.arb.address, || MandatarioClient::new(&s.e, &man).dispute());
    assert!(s.esc.get_escrow().flags.disputed);
}
fn escrow_empty(s: &S) {
    assert_eq!(s.tok.balance(&s.esc.address), 0);
    assert_eq!(s.tok.balance(&s.man), 0);
}

// ---------- caminos felices ----------

#[test]
fn h1_silence_reveal_execute_pays_provider() {
    let s = setup();
    integrity(&s);
    warp(&s, INTEGRITY);
    s.arb.execute(); // cualquiera, sin firmas
    assert_eq!(s.e.auths().len(), 0);
    assert_eq!(state(&s), State::Pagado);
    assert_eq!(paid(&s, &s.provider), NET);
    assert_eq!(s.tok.balance(&s.twfee), 30);
    escrow_empty(&s);
    assert_eq!(s.arb.try_execute(), Err(Ok(Err::BadState.into())));
}

#[test]
fn h2_approve_early_then_reveal_execute() {
    let s = setup();
    reviewing(&s);
    warp(&s, DAY);
    sign(&s, &s.client, "approve_early", (s.client.clone(),).into_val(&s.e));
    s.arb.approve_early(&s.client);
    assert_eq!(state(&s), State::LlaveRequerida);
    s.arb.reveal_key(&key(&s));
    warp(&s, INTEGRITY);
    s.arb.execute();
    assert_eq!(paid(&s, &s.provider), NET);
}

#[test]
fn h3_delivery_starts_review_without_receipt() {
    let s = setup();
    ready(&s);
    warp(&s, DAY);
    commit(&s);
    assert_eq!(state(&s), State::EnRevision);
    assert_eq!(deadline(&s), s.e.ledger().timestamp() + REVIEW);
    object(&s); // el cliente puede objetar de inmediato, por ejemplo porque no recibió el archivo
    assert_eq!(state(&s), State::Negociacion);
}

#[test]
fn h4_settle_with_both_signatures() {
    let s = setup();
    negotiating(&s);
    settle_both(&s, 5_000);
    assert_eq!(state(&s), State::Pagado);
    assert_eq!(paid(&s, &s.client), BOND + 4_985);
    assert_eq!(paid(&s, &s.provider), 4_985);
    escrow_empty(&s);
}

#[test]
fn h5_rule_then_finalize_after_wait_pays_fee_to_arbiter() {
    let s = setup();
    arbitration(&s);
    rule_by(&s, &s.arbiter, 4_000);
    s.arb.reveal_key(&key(&s)); // vía objeción: el proveedor cobra solo si entrega K
    assert_eq!(state(&s), State::Laudado);
    assert_eq!(s.arb.claimable(&s.arbiter), FEE);
    withdraw_all(&s, &s.arbiter);
    assert_eq!(s.tok.balance(&s.arbiter), FEE);
    warp(&s, FINAL - 1);
    assert_eq!(s.arb.try_finalize(), Err(Ok(Err::DeadlineNotReached.into())));
    warp(&s, 1);
    s.arb.finalize(); // cualquiera
    assert_eq!(paid(&s, &s.client), BOND + 3_988);
    assert_eq!(paid(&s, &s.provider), 5_982);
    escrow_empty(&s);
    // el honorario ya se pagó: no hay devolución
    sign(&s, &s.client, "withdraw_fees", (s.client.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_withdraw_fees(&s.client), Err(Ok(Err::FeesPaid.into())));
}

#[test]
fn h6_finalize_early_via_desist_of_loser() {
    let s = setup();
    arbitration(&s);
    rule_by(&s, &s.arbiter, 0); // todo al proveedor: solo el cliente pierde
    s.arb.reveal_key(&key(&s)); // vía objeción: el proveedor cobra solo si entrega K
    assert_eq!(s.arb.try_finalize(), Err(Ok(Err::DeadlineNotReached.into())));
    desist(&s, &s.provider); // el ganador desiste: no basta
    assert_eq!(s.arb.try_finalize(), Err(Ok(Err::DeadlineNotReached.into())));
    desist(&s, &s.client);
    s.arb.finalize();
    assert_eq!(paid(&s, &s.provider), NET);
}

#[test]
fn h7_mixed_award_needs_both_desists() {
    let s = setup();
    arbitration(&s);
    rule_by(&s, &s.arbiter, 3_000);
    s.arb.reveal_key(&key(&s)); // vía objeción: el proveedor cobra solo si entrega K
    desist(&s, &s.client);
    assert_eq!(s.arb.try_finalize(), Err(Ok(Err::DeadlineNotReached.into())));
    desist(&s, &s.provider);
    s.arb.finalize();
    assert_eq!(state(&s), State::Pagado);
}

#[test]
fn h8_substitute_takes_over() {
    let s = setup();
    arbitration(&s);
    // el sustituto no puede fallar en la ventana del árbitro
    sign(&s, &s.substitute, "rule", (s.substitute.clone(), 0u32, h32(&s, 5)).into_val(&s.e));
    assert_eq!(s.arb.try_rule(&s.substitute, &0, &h32(&s, 5)), Err(Ok(Err::NotAllowed.into())));
    warp(&s, ARB);
    assert_eq!(state(&s), State::Sustituto);
    // el árbitro ya no puede
    sign(&s, &s.arbiter, "rule", (s.arbiter.clone(), 0u32, h32(&s, 5)).into_val(&s.e));
    assert_eq!(s.arb.try_rule(&s.arbiter, &0, &h32(&s, 5)), Err(Ok(Err::NotAllowed.into())));
    rule_by(&s, &s.substitute, 10_000);
    assert_eq!(paid(&s, &s.substitute), FEE);
    assert_eq!(paid(&s, &s.arbiter), 0);
    warp(&s, FINAL);
    s.arb.finalize();
    assert_eq!(paid(&s, &s.client), BOND + NET);
}

#[test]
fn h9_integrity_claim_upheld_bond_back_to_client() {
    let s = setup();
    integrity(&s);
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 4u32, BOND).into_val(&s.e), BOND);
    s.arb.integrity_claim(&s.client, &4, &BOND);
    assert_eq!(state(&s), State::Arbitraje);
    assert_eq!(s.arb.try_execute(), Err(Ok(Err::BadState.into())));
    rule_by(&s, &s.arbiter, 10_000);
    assert_eq!(paid(&s, &s.client), BOND);
    warp(&s, FINAL);
    s.arb.finalize();
    assert_eq!(paid(&s, &s.client), BOND + NET);
    assert_eq!(paid(&s, &s.arbiter), FEE);
}

#[test]
fn h10_integrity_claim_rejected_bond_to_provider() {
    let s = setup();
    integrity(&s);
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 4u32, BOND).into_val(&s.e), BOND);
    s.arb.integrity_claim(&s.client, &4, &BOND);
    rule_by(&s, &s.arbiter, 0);
    assert_eq!(paid(&s, &s.provider), BOND);
    desist(&s, &s.client);
    s.arb.finalize();
    assert_eq!(paid(&s, &s.provider), BOND + NET);
}

// ---------- reembolsos ----------

#[test]
fn r1_no_delivery_boundary() {
    let s = setup();
    ready(&s);
    warp_to(&s, DELIVERY - 1);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::DeadlineNotReached.into())));
    warp_to(&s, DELIVERY);
    sign(&s, &s.provider, "commit_delivery", (root(&s), hk(&s)).into_val(&s.e));
    assert_eq!(s.arb.try_commit_delivery(&root(&s), &hk(&s)), Err(Ok(Err::DeadlinePassed.into())));
    s.arb.refund(); // cualquiera
    assert_eq!(state(&s), State::Reembolsado);
    assert_eq!(paid(&s, &s.client), BOND + NET);
    escrow_empty(&s);
    withdraw(&s, &s.client);
    withdraw(&s, &s.provider);
    assert_eq!(paid(&s, &s.client), BOND + NET + HALF);
    assert_eq!(paid(&s, &s.provider), HALF);
}

#[test]
fn r1b_never_activated_refunds_tw_deposit() {
    let s = setup();
    accept(&s, &s.arbiter); // el sustituto nunca acepta
    deposit(&s, &s.client);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::NotReady.into())));
    warp_to(&s, ACT);
    s.arb.refund();
    assert_eq!(paid(&s, &s.client), BOND + NET);
    withdraw(&s, &s.client);
    assert_eq!(paid(&s, &s.client), BOND + NET + HALF);
}

#[test]
fn r1c_delivery_without_key_refunds_silent_client() {
    let s = setup();
    delivered(&s);
    warp(&s, REVIEW + GRACE - 1);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::DeadlineNotReached.into())));
    warp(&s, 1);
    s.arb.refund();
    assert_eq!(paid(&s, &s.client), BOND + NET);
}

#[test]
fn r2_no_key_revealed_boundary() {
    let s = setup();
    key_required(&s);
    let d = deadline(&s);
    warp_to(&s, d - 1);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::DeadlineNotReached.into())));
    warp_to(&s, d);
    s.arb.refund();
    assert_eq!(paid(&s, &s.client), BOND + NET);
    assert_eq!(s.arb.try_reveal_key(&key(&s)), Err(Ok(Err::BadState.into())));
    withdraw(&s, &s.provider);
    assert_eq!(paid(&s, &s.provider), HALF);
}

#[test]
fn r3_substitute_absent_boundary() {
    let s = setup();
    arbitration(&s);
    warp(&s, ARB);
    let d = deadline(&s);
    warp_to(&s, d - 1);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::DeadlineNotReached.into())));
    warp_to(&s, d);
    assert_eq!(state(&s), State::Sustituto); // no avanza más: refund es explícito
    sign(&s, &s.substitute, "rule", (s.substitute.clone(), 0u32, h32(&s, 5)).into_val(&s.e));
    assert_eq!(s.arb.try_rule(&s.substitute, &0, &h32(&s, 5)), Err(Ok(Err::DeadlinePassed.into())));
    s.arb.refund();
    assert_eq!(paid(&s, &s.client), BOND + NET);
    withdraw(&s, &s.client); // sin laudo, el honorario vuelve
}

#[test]
fn r3b_integrity_claim_unanswered_pays_provider_returns_bond() {
    // r3 con la llave ya revelada: el reclamo no se resolvió y el cliente tiene el informe,
    // así que el monto va al proveedor; la fianza vuelve al cliente.
    let s = setup();
    integrity(&s);
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 1u32, BOND).into_val(&s.e), BOND);
    s.arb.integrity_claim(&s.client, &1, &BOND);
    warp(&s, ARB + SUB);
    s.arb.refund();
    assert_eq!(paid(&s, &s.client), BOND);
    assert_eq!(paid(&s, &s.provider), NET);
}

#[test]
fn r4_refund_rejected_in_other_states() {
    let s = setup();
    reviewing(&s);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::BadState.into())));
    object(&s);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::BadState.into())));
    warp(&s, NEG);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::BadState.into()))); // Arbitraje
    let s2 = setup();
    integrity(&s2);
    warp(&s2, 100 * DAY);
    assert_eq!(s2.arb.try_refund(), Err(Ok(Err::BadState.into()))); // Integridad: solo execute
    s2.arb.execute();
}

// ---------- plazos por estado (t < plazo / t >= plazo) ----------

#[test]
fn b1_object_boundary() {
    let s = setup();
    reviewing(&s);
    let d = deadline(&s);
    warp_to(&s, d);
    sign(&s, &s.client, "object", (s.client.clone(), h32(&s, 3)).into_val(&s.e));
    assert_eq!(s.arb.try_object(&s.client, &h32(&s, 3)), Err(Ok(Err::BadState.into())));
    assert_eq!(state(&s), State::LlaveRequerida);
    let s2 = setup();
    reviewing(&s2);
    warp_to(&s2, deadline(&s2) - 1);
    object(&s2);
    assert_eq!(state(&s2), State::Negociacion);
}

#[test]
fn b2_execute_and_claim_boundary() {
    let s = setup();
    integrity(&s);
    let d = deadline(&s);
    warp_to(&s, d - 1);
    assert_eq!(s.arb.try_execute(), Err(Ok(Err::DeadlineNotReached.into())));
    warp_to(&s, d);
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 1u32, BOND).into_val(&s.e), BOND);
    assert_eq!(s.arb.try_integrity_claim(&s.client, &1, &BOND), Err(Ok(Err::DeadlinePassed.into())));
    s.arb.execute();
    assert_eq!(paid(&s, &s.provider), NET);
}

#[test]
fn b3_settle_boundary() {
    let s = setup();
    negotiating(&s);
    let d = deadline(&s);
    warp_to(&s, d);
    let args: Vec<Val> = (5_000u32,).into_val(&s.e);
    let inv = MockAuthInvoke { contract: &s.arb.address, fn_name: "settle", args, sub_invokes: &[] };
    s.e.mock_auths(&[
        MockAuth { address: &s.client, invoke: &inv },
        MockAuth { address: &s.provider, invoke: &inv },
    ]);
    assert_eq!(s.arb.try_settle(&5_000), Err(Ok(Err::BadState.into())));
    let s2 = setup();
    negotiating(&s2);
    warp_to(&s2, deadline(&s2) - 1);
    settle_both(&s2, 5_000);
}

#[test]
fn b4_arbiter_window_boundary() {
    let s = setup();
    arbitration(&s);
    warp_to(&s, deadline(&s) - 1);
    rule_by(&s, &s.arbiter, 5_000);
    let s2 = setup();
    arbitration(&s2);
    warp_to(&s2, deadline(&s2));
    sign(&s2, &s2.arbiter, "rule", (s2.arbiter.clone(), 0u32, h32(&s2, 5)).into_val(&s2.e));
    assert_eq!(s2.arb.try_rule(&s2.arbiter, &0, &h32(&s2, 5)), Err(Ok(Err::NotAllowed.into())));
}

#[test]
fn b5_reveal_grace_boundary() {
    let s = setup();
    key_required(&s);
    warp_to(&s, deadline(&s) - 1);
    s.arb.reveal_key(&key(&s));
    let s2 = setup();
    key_required(&s2);
    warp_to(&s2, deadline(&s2));
    assert_eq!(s2.arb.try_reveal_key(&key(&s2)), Err(Ok(Err::DeadlinePassed.into())));
}

// ---------- entrega, llave y firmas ----------

#[test]
fn d1_single_delivery() {
    let s = setup();
    delivered(&s);
    sign(&s, &s.provider, "commit_delivery", (h32(&s, 8), hk(&s)).into_val(&s.e));
    assert_eq!(s.arb.try_commit_delivery(&h32(&s, 8), &hk(&s)), Err(Ok(Err::BadState.into())));
    assert_eq!(s.arb.get_state().root, Some(root(&s)));
}

#[test]
fn d2_commit_needs_provider_and_funding() {
    let s = setup();
    // antes de activar
    sign(&s, &s.provider, "commit_delivery", (root(&s), hk(&s)).into_val(&s.e));
    assert_eq!(s.arb.try_commit_delivery(&root(&s), &hk(&s)), Err(Ok(Err::BadState.into())));
    ready(&s);
    // sin firma del proveedor
    assert!(s.arb.try_commit_delivery(&root(&s), &hk(&s)).is_err());
}

#[test]
fn d3_only_the_client_can_object_or_approve() {
    let s = setup();
    reviewing(&s);
    // sin firma del cliente
    assert!(s.arb.try_object(&s.client, &h32(&s, 3)).is_err());
    assert!(s.arb.try_approve_early(&s.client).is_err());
    // otro firma por sí mismo
    sign(&s, &s.provider, "object", (s.provider.clone(), h32(&s, 3)).into_val(&s.e));
    assert_eq!(s.arb.try_object(&s.provider, &h32(&s, 3)), Err(Ok(Err::NotAllowed.into())));
    sign(&s, &s.provider, "approve_early", (s.provider.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_approve_early(&s.provider), Err(Ok(Err::NotAllowed.into())));
    assert_eq!(state(&s), State::EnRevision);
}

/// Riesgo declarado: una entrega vacía en el último segundo cierra la devolución simple. El cliente que objeta
/// y gana el 100 % recupera el pago, pero su mitad del honorario ya se pagó al árbitro.
#[test]
fn d4_fake_delivery_costs_client_half_the_fee() {
    let s = setup();
    ready(&s);
    warp_to(&s, DELIVERY - 1);
    commit(&s);
    warp(&s, 1);
    assert_eq!(s.arb.try_refund(), Err(Ok(Err::BadState.into())));
    object(&s);
    warp(&s, NEG);
    rule_by(&s, &s.arbiter, BPS);
    warp(&s, FINAL);
    s.arb.finalize();
    assert_eq!(paid(&s, &s.client), BOND + NET);
    sign(&s, &s.client, "withdraw_fees", (s.client.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_withdraw_fees(&s.client), Err(Ok(Err::FeesPaid.into())));
}

#[test]
fn k1_reveal_wrong_key_fails() {
    let s = setup();
    key_required(&s);
    let bad = Bytes::from_array(&s.e, &[8u8; 32]);
    assert_eq!(s.arb.try_reveal_key(&bad), Err(Ok(Err::WrongKey.into())));
    assert_eq!(state(&s), State::LlaveRequerida);
    s.arb.reveal_key(&key(&s));
    assert_eq!(s.arb.get_state().key, Some(key(&s)));
}

#[test]
fn k2_reveal_before_review_ends_fails() {
    let s = setup();
    reviewing(&s);
    assert_eq!(s.arb.try_reveal_key(&key(&s)), Err(Ok(Err::BadState.into())));
}

#[test]
fn k3_tw_dispute_cannot_block_reveal_nor_payment() {
    let s = setup();
    key_required(&s);
    force_tw_dispute(&s);
    s.arb.reveal_key(&key(&s)); // solo revisa estado y hash
    assert_eq!(state(&s), State::Integridad);
    warp(&s, INTEGRITY);
    s.arb.execute(); // TW en disputa: paga al proveedor vía resolve_dispute
    assert_eq!(paid(&s, &s.provider), NET);
    escrow_empty(&s);
}

#[test]
fn s1_settle_needs_both_signatures() {
    let s = setup();
    negotiating(&s);
    sign(&s, &s.client, "settle", (5_000u32,).into_val(&s.e));
    assert!(s.arb.try_settle(&5_000).is_err());
    sign(&s, &s.provider, "settle", (5_000u32,).into_val(&s.e));
    assert!(s.arb.try_settle(&5_000).is_err());
    assert_eq!(state(&s), State::Negociacion);
    assert_eq!(s.tok.balance(&s.esc.address), AMT);
}

#[test]
fn s2_settle_refunds_fees() {
    let s = setup();
    negotiating(&s);
    settle_both(&s, 10_000);
    withdraw(&s, &s.client);
    withdraw(&s, &s.provider);
    assert_eq!(paid(&s, &s.client), BOND + NET + HALF);
    assert_eq!(paid(&s, &s.provider), HALF);
}

#[test]
fn s3_rule_needs_signature_and_outsider_rejected() {
    let s = setup();
    arbitration(&s);
    assert!(s.arb.try_rule(&s.arbiter, &0, &h32(&s, 5)).is_err());
    sign(&s, &s.client, "rule", (s.client.clone(), 10_000u32, h32(&s, 5)).into_val(&s.e));
    assert_eq!(s.arb.try_rule(&s.client, &10_000, &h32(&s, 5)), Err(Ok(Err::NotAllowed.into())));
    sign(&s, &s.arbiter, "rule", (s.arbiter.clone(), 10_001u32, h32(&s, 5)).into_val(&s.e));
    assert_eq!(s.arb.try_rule(&s.arbiter, &10_001, &h32(&s, 5)), Err(Ok(Err::BadSplit.into())));
}

#[test]
fn s4_rule_without_dispute_rejected() {
    let s = setup();
    integrity(&s);
    sign(&s, &s.arbiter, "rule", (s.arbiter.clone(), 0u32, h32(&s, 5)).into_val(&s.e));
    assert_eq!(s.arb.try_rule(&s.arbiter, &0, &h32(&s, 5)), Err(Ok(Err::NotAllowed.into())));
}

// ---------- honorario y activación ----------

#[test]
fn f1_fees_returned_when_no_dispute() {
    let s = setup();
    integrity(&s);
    assert_eq!(s.tok.balance(&s.arb.address), FEE);
    // en curso no se puede retirar
    sign(&s, &s.client, "withdraw_fees", (s.client.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_withdraw_fees(&s.client), Err(Ok(Err::BadState.into())));
    warp(&s, INTEGRITY);
    s.arb.execute();
    withdraw(&s, &s.client);
    withdraw(&s, &s.provider);
    withdraw_all(&s, &s.provider);
    assert_eq!(s.tok.balance(&s.arb.address), 0);
    assert_eq!(s.tok.balance(&s.provider), NET + HALF);
    sign(&s, &s.client, "withdraw_fees", (s.client.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_withdraw_fees(&s.client), Err(Ok(Err::NothingToWithdraw.into())));
}

#[test]
fn f2_withdraw_in_creado_blocks_activation() {
    let s = setup();
    accept(&s, &s.arbiter);
    accept(&s, &s.substitute);
    deposit(&s, &s.client);
    deposit(&s, &s.provider);
    withdraw(&s, &s.provider);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::NotReady.into())));
    deposit(&s, &s.provider);
    s.arb.activate();
}

#[test]
fn f3_appointment_only_before_funding_and_only_named() {
    let s = setup();
    sign(&s, &s.client, "accept_appointment", (s.client.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_accept_appointment(&s.client), Err(Ok(Err::NotAllowed.into())));
    assert!(s.arb.try_accept_appointment(&s.arbiter).is_err()); // sin firma
    ready(&s);
    sign(&s, &s.arbiter, "accept_appointment", (s.arbiter.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_accept_appointment(&s.arbiter), Err(Ok(Err::BadState.into())));
    sign_pay(&s, &s.client, "deposit_fees", (s.client.clone(),).into_val(&s.e), HALF);
    assert_eq!(s.arb.try_deposit_fees(&s.client), Err(Ok(Err::BadState.into())));
}

#[test]
fn f4_activate_rejects_platform_fee() {
    let s = setup_with(100);
    accept(&s, &s.arbiter);
    accept(&s, &s.substitute);
    deposit(&s, &s.client);
    deposit(&s, &s.provider);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::BadEscrow.into())));
}

#[test]
fn f5_activate_after_activation_deadline_rejected() {
    let s = setup();
    accept(&s, &s.arbiter);
    accept(&s, &s.substitute);
    deposit(&s, &s.client);
    deposit(&s, &s.provider);
    warp_to(&s, ACT);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::DeadlinePassed.into())));
}

#[test]
fn f6_delivery_deadline_counts_from_activation() {
    let s = setup();
    warp_to(&s, ACT - 1);
    ready(&s);
    assert_eq!(deadline(&s), ACT - 1 + DELIVERY);
    warp_to(&s, ACT + 1); // ya pasó el plazo de activación, no el de entrega
    commit(&s);
    assert_eq!(state(&s), State::EnRevision);
}

#[test]
fn f7_constructor_rejects_bad_durations() {
    let e = Env::default();
    e.mock_all_auths();
    let a = || Address::generate(&e);
    let mk = |review: u64, min_bond: i128| Cfg {
        escrow: a(), escrow_wasm: BytesN::from_array(&e, &[0; 32]), mandatario_wasm: e.upload(Mandatario),
        tw_fee: a(), token: a(), client: a(), provider: a(), arbiter: a(), substitute: a(),
        terms_hash: BytesN::from_array(&e, &[0; 32]), fee_amount: FEE, min_bond, bond_return_bps: 5_000,
        amount: AMT, milestones_hash: m0_hash(&e),
        dur: Durations { activation: ACT, delivery: DELIVERY, review, reveal_grace: GRACE,
            integrity: INTEGRITY, negotiation: NEG, arbiter: ARB, substitute: SUB, finalize_wait: FINAL },
    };
    for (review, bond) in [(0u64, MIN_BOND), (MAX_DUR + 1, MIN_BOND), (REVIEW, 0)] {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.register(Arbitro, (mk(review, bond),))));
        assert!(r.is_err());
    }
    e.register(Arbitro, (mk(REVIEW, MIN_BOND),)); // la configuración válida sí despliega
}

#[test]
fn w1_pull_payment_withdraw() {
    let s = setup();
    integrity(&s);
    warp(&s, INTEGRITY);
    s.arb.execute();
    assert_eq!(s.tok.balance(&s.provider), 0);
    assert_eq!(s.arb.claimable(&s.provider), NET);
    assert!(s.arb.try_withdraw(&s.provider).is_err()); // sin firma
    withdraw_all(&s, &s.provider);
    assert_eq!(s.tok.balance(&s.provider), NET);
    sign(&s, &s.provider, "withdraw", (s.provider.clone(),).into_val(&s.e));
    assert_eq!(s.arb.try_withdraw(&s.provider), Err(Ok(Err::NothingToWithdraw.into())));
}

#[test]
fn m1_mandatario_obeys_only_arbitro() {
    let s = setup();
    let m = MandatarioClient::new(&s.e, &s.man);
    s.e.mock_auths(&[MockAuth {
        address: &s.client,
        invoke: &MockAuthInvoke { contract: &s.man, fn_name: "dispute", args: ().into_val(&s.e), sub_invokes: &[] },
    }]);
    assert!(m.try_dispute().is_err());
    assert!(!s.esc.get_escrow().flags.disputed);
}
mod audit;
mod review2;
mod review3;
