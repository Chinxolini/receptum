//! Revisión independiente 3: hallazgos convertidos en pruebas del comportamiento corregido.
use super::*;

/// Montaje como `setup_opts(STD)` pero con monto y umbral de fianza propios.
fn setup_big<'a>(amt: i128, bond_bps: u32) -> S<'a> {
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
    let tok = token::Client::new(&e, &sac.address());
    let mint = token::StellarAssetClient::new(&e, &sac.address());
    mint.mint(&client, &(amt + HALF + BOND));
    mint.mint(&provider, &HALF);
    let cfg = Cfg {
        escrow: esc_id.clone(), escrow_wasm, mandatario_wasm, tw_fee: twfee.clone(), token: sac.address(),
        client: client.clone(), provider: provider.clone(), arbiter: arbiter.clone(), substitute: substitute.clone(),
        terms_hash: BytesN::from_array(&e, &[1u8; 32]), fee_amount: FEE, min_bond: MIN_BOND,
        bond_return_bps: bond_bps, amount: amt, milestones_hash: m0_hash(&e),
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
        amount: amt, platform_fee: 0,
        milestones: vec![&e, tw::Milestone { description: String::from_str(&e, "m0"),
            status: String::from_str(&e, "pending"), evidence: String::from_str(&e, ""), approved: false }],
        flags: tw::Flags { disputed: false, released: false, resolved: false },
        trustline: tw::Trustline { address: sac.address() }, receiver_memo: 0,
    };
    esc.initialize_escrow(&props);
    esc.fund_escrow(&client, &props, &amt);
    e.set_auths(&[]);
    S { e, esc, arb, man, tok, sac: sac.address(), client, provider, arbiter, substitute, twfee }
}

/// 1e20 unidades base = 100 tokens de 18 decimales.
const BIG: i128 = 100_000_000_000_000_000_000;

/// Control: sin excedente, el r1 con monto grande funciona.
#[test]
fn rv3_1_big_amount_refund_ok_without_surplus() {
    let s = setup_big(BIG, 5_000);
    delivered(&s);
    warp(&s, REVIEW + GRACE);
    s.arb.refund();
    assert_eq!(state(&s), State::Reembolsado);
}

fn dust(s: &S, from_arbiter: bool) {
    let g = if from_arbiter { s.arbiter.clone() } else { Address::generate(&s.e) };
    s.e.mock_all_auths();
    token::StellarAssetClient::new(&s.e, &s.sac).mint(&g, &1);
    s.tok.transfer(&g, &s.esc.address, &1);
    s.e.set_auths(&[]);
}

/// H1. Con 1e20 unidades y 1 unidad de excedente, refund ya no desborda (mul_div en I256).
#[test]
fn rv3_2_one_unit_surplus_with_big_amount_refunds() {
    let s = setup_big(BIG, 5_000);
    delivered(&s);
    dust(&s, false);
    warp(&s, REVIEW + GRACE);
    s.arb.refund();
    assert_eq!(state(&s), State::Reembolsado);
    let net = BIG + 1 - (BIG + 1) * 3 / 1000; // 0,3 % de TW
    assert!((s.arb.claimable(&s.client) - net).abs() <= 1);
    escrow_empty(&s);
}

/// H1. Settle y finalize con monto grande y excedente también funcionan.
#[test]
fn rv3_3_surplus_with_big_amount_settle_and_finalize() {
    let s = setup_big(BIG, 5_000);
    negotiating(&s);
    dust(&s, true);
    settle_both(&s, 5_000);
    assert_eq!(state(&s), State::Pagado);
    let c = s.arb.claimable(&s.client);
    let p = s.arb.claimable(&s.provider);
    assert!(c > 0 && p > 0 && (c - p).abs() <= 2);
    escrow_empty(&s);

    let s2 = setup_big(BIG, 5_000);
    arbitration(&s2);
    dust(&s2, true);
    rule_by(&s2, &s2.arbiter, BPS);
    warp(&s2, FINAL);
    s2.arb.finalize();
    assert_eq!(state(&s2), State::Pagado);
    escrow_empty(&s2);
}

/// H2. bond_return_bps = 0 se rechaza en el constructor.
#[test]
fn rv3_4_bond_bps_zero_rejected() {
    let r = std::panic::catch_unwind(|| {
        let _ = setup_big(AMT, 0);
    });
    assert!(r.is_err());
}

/// Control: con 1e18 el mismo excedente funciona.
#[test]
fn rv3_5_surplus_ok_below_threshold() {
    let s2 = setup_big(1_000_000_000_000_000_000, 5_000);
    delivered(&s2);
    dust(&s2, true);
    warp(&s2, REVIEW + GRACE);
    s2.arb.refund();
    assert_eq!(state(&s2), State::Reembolsado);
}
