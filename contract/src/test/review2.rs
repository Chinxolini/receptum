//! Revisión independiente 2: hallazgos convertidos en pruebas del comportamiento corregido.
use super::*;

/// Montaje con monto del escrow y fondeo configurables.
fn setup2<'a>(esc_amount: i128, fund: i128) -> S<'a> {
    let e = Env::default();
    e.mock_all_auths();
    let client = Address::generate(&e);
    let provider = Address::generate(&e);
    let arbiter = Address::generate(&e);
    let substitute = Address::generate(&e);
    let twfee = Address::generate(&e);
    let admin = Address::generate(&e);
    let esc_id = e.register(tw::WASM, ());
    let escrow_wasm = e.deployer().upload_contract_wasm(tw::WASM);
    let mandatario_wasm = e.upload(Mandatario);
    let sac = e.register_stellar_asset_contract_v2(admin);
    sac.issuer().set_flag(soroban_sdk::testutils::IssuerFlags::RevocableFlag);
    let tok = token::Client::new(&e, &sac.address());
    let mint = token::StellarAssetClient::new(&e, &sac.address());
    mint.mint(&client, &(AMT + HALF + BOND));
    mint.mint(&provider, &HALF);
    let cfg = Cfg {
        escrow: esc_id.clone(), escrow_wasm, mandatario_wasm, tw_fee: twfee.clone(), token: sac.address(),
        client: client.clone(), provider: provider.clone(), arbiter: arbiter.clone(), substitute: substitute.clone(),
        terms_hash: BytesN::from_array(&e, &[1u8; 32]), fee_amount: FEE, min_bond: MIN_BOND,
        bond_return_bps: 5_000, amount: AMT, milestones_hash: m0_hash(&e),
        dur: Durations { activation: ACT, delivery: DELIVERY, review: REVIEW, reveal_grace: GRACE,
            integrity: INTEGRITY, negotiation: NEG, arbiter: ARB, substitute: SUB, finalize_wait: FINAL },
    };
    let arb_id = e.register(Arbitro, (cfg,));
    let arb = ArbitroClient::new(&e, &arb_id);
    let man = arb.mandatario();
    let esc = tw::Client::new(&e, &esc_id);
    let props = tw::Escrow {
        engagement_id: String::from_str(&e, "E1"), title: String::from_str(&e, "t"),
        description: String::from_str(&e, "d"),
        roles: tw::Roles { approver: man.clone(), service_provider: man.clone(), platform: man.clone(),
            release_signer: arb_id.clone(), dispute_resolver: arb_id.clone(), receiver: arb_id.clone() },
        amount: esc_amount, platform_fee: 0,
        milestones: vec![&e, tw::Milestone { description: String::from_str(&e, "m0"),
            status: String::from_str(&e, "pending"), evidence: String::from_str(&e, ""), approved: false }],
        flags: tw::Flags { disputed: false, released: false, resolved: false },
        trustline: tw::Trustline { address: sac.address() }, receiver_memo: 0,
    };
    esc.initialize_escrow(&props);
    if fund > 0 {
        esc.fund_escrow(&client, &props, &fund);
    }
    e.set_auths(&[]);
    S { e, esc, arb, man, tok, sac: sac.address(), client, provider, arbiter, substitute, twfee }
}

fn freeze(s: &S, who: &Address) {
    s.e.mock_all_auths();
    token::StellarAssetClient::new(&s.e, &s.sac).set_authorized(who, &false);
    s.e.set_auths(&[]);
}
fn ready_no_activate(s: &S) {
    accept(s, &s.arbiter);
    accept(s, &s.substitute);
    deposit(s, &s.client);
    deposit(s, &s.provider);
}

/// R1. Fondeo que llega tras un reembolso r1 con TW vacío: sweep() lo rescata (disputa + resolución) para el cliente.
#[test]
fn rv1_funding_after_empty_refund_is_rescued() {
    let s = setup2(AMT, 0);
    warp(&s, ACT);
    s.arb.refund();
    assert_eq!(state(&s), State::Reembolsado);
    s.e.mock_all_auths();
    let props = s.esc.get_escrow();
    s.esc.fund_escrow(&s.client, &props, &AMT);
    s.e.set_auths(&[]);
    s.arb.sweep(); // cualquiera
    assert_eq!(s.arb.claimable(&s.client), NET);
    escrow_empty(&s);
}

/// R2. El monto del escrow queda fijado en Cfg: un escrow con otro `amount` no activa.
#[test]
fn rv2_escrow_amount_pinned() {
    let s = setup2(10, AMT);
    ready_no_activate(&s);
    assert_eq!(s.arb.try_activate(), Err(Ok(Err::BadEscrow.into())));
}

/// R2b. Los hitos también: otra descripción cambia la huella y no activa.
#[test]
fn rv2b_milestones_pinned() {
    let s = setup();
    let other = milestones_hash(&s.e, vec![&s.e, String::from_str(&s.e, "m1")]);
    assert_ne!(other, s.arb.get_cfg().milestones_hash);
    let s2 = setup_opts(Opts { status: "pending", ..STD });
    assert_eq!(s2.arb.get_cfg().milestones_hash, m0_hash(&s2.e));
    ready(&s2); // la huella correcta activa
}

/// R3. Riesgo aceptado y documentado en el README: con la cuenta tw_fee congelada, toda salida de TW revierte.
#[test]
fn rv3_frozen_tw_fee_account_blocks_every_exit_documented() {
    let s = setup();
    integrity(&s);
    freeze(&s, &s.twfee);
    warp(&s, INTEGRITY);
    assert!(s.arb.try_execute().is_err());
    assert_eq!(s.tok.balance(&s.esc.address), AMT);
}

#[test]
fn rv3b_frozen_tw_fee_blocks_refund_documented() {
    let s = setup();
    ready(&s);
    freeze(&s, &s.twfee);
    warp(&s, DELIVERY);
    assert!(s.arb.try_refund().is_err());
}

/// R4. Laudo con parte al proveedor sin K revelada: vencido el plazo de la llave, todo al cliente.
#[test]
fn rv4_award_to_provider_without_key_goes_to_client() {
    let s = setup();
    arbitration(&s);
    rule_by(&s, &s.arbiter, 0);
    desist(&s, &s.client);
    assert_eq!(s.arb.try_finalize(), Err(Ok(Err::NotReady.into()))); // espera la llave
    warp(&s, GRACE);
    assert_eq!(s.arb.try_reveal_key(&key(&s)), Err(Ok(Err::DeadlinePassed.into())));
    s.arb.finalize();
    assert_eq!(paid(&s, &s.client), BOND + NET);
    assert_eq!(paid(&s, &s.provider), 0);
}

/// R4b. Si el proveedor revela K tras el laudo, cobra su parte.
#[test]
fn rv4b_award_after_key_reveal_pays_provider() {
    let s = setup();
    arbitration(&s);
    rule_by(&s, &s.arbiter, 0);
    let bad = Bytes::from_array(&s.e, &[8u8; 32]);
    assert_eq!(s.arb.try_reveal_key(&bad), Err(Ok(Err::WrongKey.into())));
    warp(&s, GRACE - 1);
    s.arb.reveal_key(&key(&s));
    assert_eq!(state(&s), State::Laudado);
    desist(&s, &s.client);
    s.arb.finalize();
    assert_eq!(paid(&s, &s.provider), NET);
}

/// R4c. Laudo 100 % al cliente no necesita K.
#[test]
fn rv4c_full_client_award_needs_no_key() {
    let s = setup();
    arbitration(&s);
    rule_by(&s, &s.arbiter, 10_000);
    desist(&s, &s.provider);
    s.arb.finalize();
    assert_eq!(paid(&s, &s.client), BOND + NET);
}

/// R5. Fianza: vuelve al cliente solo si obtiene >= bond_return_bps (50 %).
#[test]
fn rv5_bond_threshold_and_accounting() {
    let s = setup();
    integrity(&s);
    s.e.mock_all_auths();
    token::StellarAssetClient::new(&s.e, &s.sac).mint(&s.client, &1_000);
    let p = s.esc.get_escrow();
    s.esc.fund_escrow(&s.client, &p, &777);
    s.e.set_auths(&[]);
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 0u32, BOND).into_val(&s.e), BOND);
    s.arb.integrity_claim(&s.client, &0, &BOND);
    warp(&s, ARB);
    rule_by(&s, &s.substitute, 3_333);
    assert_eq!(s.arb.claimable(&s.provider), BOND); // 33 % < 50 %: fianza al proveedor
    warp(&s, FINAL);
    s.arb.finalize();
    let st = s.arb.get_state();
    let sum = s.arb.claimable(&s.client) + s.arb.claimable(&s.provider) + s.arb.claimable(&s.substitute)
        + s.arb.claimable(&s.arbiter) + st.client_fee + st.provider_fee;
    assert_eq!(sum, s.tok.balance(&s.arb.address));
    withdraw_all(&s, &s.provider);
    sign(&s, &s.provider, "withdraw", (s.provider.clone(),).into_val(&s.e));
    assert!(s.arb.try_withdraw(&s.provider).is_err());
    escrow_empty(&s);
}

#[test]
fn rv5b_bond_returns_at_threshold() {
    let s = setup();
    integrity(&s);
    sign_pay(&s, &s.client, "integrity_claim", (s.client.clone(), 0u32, BOND).into_val(&s.e), BOND);
    s.arb.integrity_claim(&s.client, &0, &BOND);
    rule_by(&s, &s.arbiter, 5_000);
    assert_eq!(s.arb.claimable(&s.client), BOND);
}

/// R5c. El constructor rechaza tw_fee o el propio contrato como parte, y árbitro = cliente.
#[test]
fn rv5c_constructor_rejects_overlapping_roles() {
    let e = Env::default();
    e.mock_all_auths();
    let a = || Address::generate(&e);
    let (cl, pr) = (a(), a());
    let mk = |arbiter: Address, tw_fee: Address| Cfg {
        escrow: a(), escrow_wasm: BytesN::from_array(&e, &[0; 32]), mandatario_wasm: e.upload(Mandatario),
        tw_fee, token: a(), client: cl.clone(), provider: pr.clone(), arbiter, substitute: a(),
        terms_hash: BytesN::from_array(&e, &[0; 32]), fee_amount: FEE, min_bond: MIN_BOND,
        bond_return_bps: 5_000, amount: AMT, milestones_hash: m0_hash(&e),
        dur: Durations { activation: ACT, delivery: DELIVERY, review: REVIEW, reveal_grace: GRACE,
            integrity: INTEGRITY, negotiation: NEG, arbiter: ARB, substitute: SUB, finalize_wait: FINAL },
    };
    for c in [mk(cl.clone(), a()), mk(a(), pr.clone()), mk(a(), cl.clone())] {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.register(Arbitro, (c,))));
        assert!(r.is_err());
    }
    let me = Address::generate(&e);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.register_at(&me, Arbitro, (mk(a(), me.clone()),))));
    assert!(r.is_err());
}
