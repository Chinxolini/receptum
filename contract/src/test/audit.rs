//! Hallazgos de la revisión independiente, convertidos en pruebas del comportamiento corregido.
use super::*;
use soroban_sdk::{contract, contractimpl};

/// Mandatario impostor: responde boss()/escrow() bien, pero se niega a disputar.
#[contract]
pub struct FakeMan;
#[contractimpl]
impl FakeMan {
    pub fn __constructor(e: Env, boss: Address, escrow: Address) {
        e.storage().instance().set(&0u32, &boss);
        e.storage().instance().set(&1u32, &escrow);
    }
    pub fn boss(e: Env) -> Address { e.storage().instance().get(&0u32).unwrap() }
    pub fn escrow(e: Env) -> Address { e.storage().instance().get(&1u32).unwrap() }
    pub fn approve(_e: Env, _idx: u32) { panic!("rehen") }
    pub fn dispute(_e: Env) { panic!("rehen") }
}
fn mk_fake(e: &Env, arb: &Address, esc: &Address) -> Address {
    e.register(FakeMan, (arb.clone(), esc.clone()))
}
fn fund_extra(s: &S, amt: i128) {
    s.e.mock_all_auths();
    token::StellarAssetClient::new(&s.e, &s.sac).mint(&s.client, &amt);
    let props = s.esc.get_escrow();
    s.esc.fund_escrow(&s.client, &props, &amt);
    s.e.set_auths(&[]);
}

/// 1. Hallazgo 4: polvo antes de activar ya no bloquea; el excedente vuelve al cliente al final.
#[test]
fn a1_dust_before_activation_is_tolerated_and_returned() {
    let s = setup();
    let griefer = Address::generate(&s.e);
    s.e.mock_all_auths();
    token::StellarAssetClient::new(&s.e, &s.sac).mint(&griefer, &1);
    s.tok.transfer(&griefer, &s.esc.address, &1);
    s.e.set_auths(&[]);
    integrity(&s); // incluye activate
    warp(&s, INTEGRITY);
    s.arb.execute();
    assert_eq!(paid(&s, &s.provider), NET);
    assert_eq!(s.arb.claimable(&s.client), 1);
    escrow_empty(&s);
}

/// 2. Hallazgo 2: un hito con status "" se rechaza al activar (antes atrapaba los fondos tras revelar K).
#[test]
fn a2_empty_milestone_status_rejected_at_activation() {
    let s = setup_opts(Opts { status: "", ..STD });
    accept(&s, &s.arbiter);
    accept(&s, &s.substitute);
    deposit(&s, &s.client);
    deposit(&s, &s.provider);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::BadEscrow.into())));
    warp_to(&s, ACT);
    s.arb.refund(); // y el dinero sale por r1 (vía disputa, que no aprueba hitos)
    assert_eq!(paid(&s, &s.client), BOND + NET);
}

/// 3. Hallazgo 5: sobrefondeo tras activar se barre con withdraw_remaining_funds y va al cliente.
#[test]
fn a3_overfunding_after_activation_returned_to_client() {
    let s = setup();
    integrity(&s);
    fund_extra(&s, 5_000);
    warp(&s, INTEGRITY);
    s.arb.execute();
    assert_eq!(paid(&s, &s.provider), NET);
    assert_eq!(s.arb.claimable(&s.client), 4_985);
    escrow_empty(&s);
}

/// 3b. Lo que llegue a TW después de terminar se recupera con sweep().
#[test]
fn a3b_late_funding_swept_after_done() {
    let s = setup();
    integrity(&s);
    warp(&s, INTEGRITY);
    s.arb.execute();
    assert_eq!(s.arb.try_sweep(), Err(Ok(Err::NothingToWithdraw.into())));
    fund_extra(&s, 1_000);
    s.arb.sweep();
    assert_eq!(s.arb.claimable(&s.client), 997);
    escrow_empty(&s);
}

/// 4. Hallazgo 3: una parte que no puede recibir ya no bloquea el cobro de la otra (pagos pull).
#[test]
fn a4_unreceivable_party_does_not_block_other() {
    let s = setup();
    arbitration(&s);
    rule_by(&s, &s.arbiter, 100); // 1 % al cliente, 99 % al proveedor
    s.arb.reveal_key(&key(&s)); // vía objeción: el proveedor cobra solo si entrega K
    s.e.mock_all_auths();
    token::StellarAssetClient::new(&s.e, &s.sac).set_authorized(&s.client, &false);
    s.e.set_auths(&[]);
    warp(&s, FINAL);
    s.arb.finalize();
    withdraw_all(&s, &s.provider);
    assert_eq!(s.tok.balance(&s.provider), 9_871);
    sign(&s, &s.client, "withdraw", (s.client.clone(),).into_val(&s.e));
    assert!(s.arb.try_withdraw(&s.client).is_err()); // congelado: su saldo queda acreditado
    assert_eq!(s.arb.claimable(&s.client), 99);
    escrow_empty(&s);
}

/// 4b. El proveedor congelado no bloquea el reembolso del cliente.
#[test]
fn a4b_frozen_provider_does_not_block_refund() {
    let s = setup();
    delivered(&s);
    s.e.mock_all_auths();
    token::StellarAssetClient::new(&s.e, &s.sac).set_authorized(&s.provider, &false);
    s.e.set_auths(&[]);
    warp(&s, REVIEW + GRACE);
    s.arb.refund();
    withdraw_all(&s, &s.client);
    assert_eq!(s.tok.balance(&s.client), BOND + NET);
}

/// 5. Hallazgo 1: un Mandatario impostor en los roles de TW, o un escrow con otro código, no activan.
#[test]
fn a5_fake_mandatario_rejected_at_activation() {
    let s = setup_opts(Opts { fake_man: Some(mk_fake), ..STD });
    assert_ne!(s.man, s.arb.mandatario());
    accept(&s, &s.arbiter);
    accept(&s, &s.substitute);
    deposit(&s, &s.client);
    deposit(&s, &s.provider);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::BadEscrow.into())));
    assert_eq!(state(&s), State::Creado);
}

#[test]
fn a5b_escrow_with_unexpected_code_rejected() {
    let s = setup_opts(Opts { wrong_escrow_wasm: true, ..STD });
    accept(&s, &s.arbiter);
    accept(&s, &s.substitute);
    deposit(&s, &s.client);
    deposit(&s, &s.provider);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::BadEscrow.into())));
}

#[test]
fn a5c_mandatario_is_deployed_by_arbitro() {
    let s = setup();
    let m = MandatarioClient::new(&s.e, &s.arb.mandatario());
    assert_eq!(m.boss(), s.arb.address);
    assert_eq!(m.escrow(), s.esc.address);
}

/// 6. Hallazgo 6: fianza bajo el mínimo se rechaza; r3 con llave revelada no devuelve todo al cliente.
#[test]
fn a6_min_bond_and_r3_after_reveal_pays_provider() {
    let s = setup();
    integrity(&s);
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 0u32, 1i128).into_val(&s.e), 1);
    assert_eq!(s.arb.try_integrity_claim(&s.client, &0, &1), Err(Ok(Err::BadBond.into())));
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 0u32, MIN_BOND).into_val(&s.e), MIN_BOND);
    s.arb.integrity_claim(&s.client, &0, &MIN_BOND);
    warp(&s, ARB + SUB);
    s.arb.refund();
    assert_eq!(state(&s), State::Reembolsado);
    assert_eq!(paid(&s, &s.provider), NET);
    assert_eq!(paid(&s, &s.client), BOND);
}
